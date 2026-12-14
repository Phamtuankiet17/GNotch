// Music sources. All built-in sources are ad-free; YouTube is optional (off by default) via yt-dlp.
const APP_NAME = 'GNotch';
let audiusHost = null;
const ytUrlCache = new Map(); // ytid -> { url, exp }
const ytInFlight = new Map(); // ytid -> Promise<string>
let discoverCache = null; // { items, exp }

function ageDaysFromIso(iso) {
  if (!iso) return null;
  const ms = Date.parse(iso);
  if (!Number.isFinite(ms)) return null;
  const days = Math.floor((Date.now() - ms) / 86_400_000);
  return days >= 0 ? days : 0;
}

function normKey(s) {
  return String(s || '')
    .replace(/\([^)]*\)|\[[^\]]*\]/g, ' ')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

async function getJson(url) {
  // Timeout so one slow/blocked source can't freeze search on weak networks.
  const r = await fetch(url, { signal: AbortSignal.timeout(4500) });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.json();
}

async function audiusBase() {
  if (!audiusHost) {
    const { data } = await getJson('https://api.audius.co');
    const hosts = (Array.isArray(data) ? data : []).filter(u => typeof u === 'string' && u.startsWith('https://'));
    if (!hosts.length) throw new Error('No Audius host available');
    audiusHost = hosts[Math.floor(Math.random() * hosts.length)];
  }
  return audiusHost;
}

const Sources = {
  local: {
    label: 'Local', ads: false,
    async search(q) {
      const list = await window.__TAURI__.core.invoke('search_local', { query: q });
      return list.map(t => ({
        id: 'local:' + t.path, source: 'local', title: t.name, artist: 'Local', cover: '',
        path: t.path, plays: 0, ageDays: null, bucket: '',
      }));
    },
    async url(t) { return window.__TAURI__.core.convertFileSrc(t.path); },
  },
  youtube: {
    label: 'YouTube', ads: false,
    async search(q) {
      const list = await window.__TAURI__.core.invoke('yt_search', { query: q });
      return list.map(t => ({
        id: 'yt:' + t.id, source: 'youtube', title: t.title, artist: t.artist, cover: t.cover,
        ytid: t.id, plays: t.plays || 0, ageDays: t.age_days ?? null, bucket: t.bucket || '',
      }));
    },
    async url(t, fresh = false) {
      if (!fresh) {
        const hit = ytUrlCache.get(t.ytid);
        if (hit && hit.exp > Date.now()) return hit.url;
        const pending = ytInFlight.get(t.ytid);
        if (pending) return pending;
      }
      const p = window.__TAURI__.core
        .invoke('yt_stream', { id: t.ytid, forceYtdlp: fresh })
        .then(url => {
          ytUrlCache.set(t.ytid, { url, exp: Date.now() + 15 * 60_000 });
          return url;
        })
        .finally(() => ytInFlight.delete(t.ytid));
      if (!fresh) ytInFlight.set(t.ytid, p);
      return p;
    },
  },
  audius: {
    label: 'Audius', ads: false,
    async search(q) {
      const b = await audiusBase();
      try {
        const { data } = await getJson(`${b}/v1/tracks/search?query=${encodeURIComponent(q)}&app_name=${APP_NAME}`);
        return (data || []).slice(0, 15).map(t => ({
          id: 'audius:' + t.id, source: 'audius', title: t.title, artist: t.user?.name || '',
          cover: t.artwork?.['150x150'] || '', aid: t.id,
          plays: Number(t.play_count) || 0,
          ageDays: ageDaysFromIso(t.release_date || t.created_at),
          bucket: '',
        }));
      } catch (e) {
        audiusHost = null; // rotate off dead node on next attempt
        throw e;
      }
    },
    async url(t) {
      const raw = `${await audiusBase()}/v1/tracks/${encodeURIComponent(t.aid)}/stream?app_name=${APP_NAME}`;
      return window.__TAURI__.core.invoke('proxy_audio_url', { url: raw });
    },
  },
  archive: {
    label: 'Archive', ads: false,
    async search(q) {
      const query = encodeURIComponent(`(${q}) AND mediatype:audio AND (collection:audio_music OR collection:etree OR subject:music)`);
      const j = await getJson(`https://archive.org/advancedsearch.php?q=${query}&fl[]=identifier&fl[]=title&fl[]=creator&fl[]=downloads&fl[]=date&sort[]=downloads+desc&rows=10&output=json`);
      return (j.response?.docs || []).map(d => ({
        id: 'archive:' + d.identifier, source: 'archive',
        title: [].concat(d.title || d.identifier)[0], artist: [].concat(d.creator || '')[0],
        cover: `https://archive.org/services/img/${encodeURIComponent(d.identifier)}`, ident: d.identifier,
        plays: Number(d.downloads) || 0,
        ageDays: ageDaysFromIso([].concat(d.date || '')[0]),
        bucket: '',
      }));
    },
    async url(t) {
      const id = encodeURIComponent(t.ident);
      const j = await getJson(`https://archive.org/metadata/${id}`);
      const files = Array.isArray(j.files) ? j.files : [];
      const f = files.find(f => /\.mp3$/i.test(f.name)) || files.find(f => /\.(ogg|m4a|flac)$/i.test(f.name));
      if (!f) throw new Error('No audio file found');
      const raw = `https://archive.org/download/${id}/${f.name.split('/').map(encodeURIComponent).join('/')}`;
      return window.__TAURI__.core.invoke('proxy_audio_url', { url: raw });
    },
  },
};
const ORDER = ['local', 'youtube', 'audius', 'archive'];

// Always rank Trending tracks first, followed immediately by New Releases, then remaining matches.
function rankResults(items, q) {
  const qn = normKey(q);
  const titleHit = t => {
    if (qn.length < 2) return 0;
    const tn = normKey(t.title);
    if (tn === qn) return 2;
    if (tn.includes(qn)) return 1;
    return 0;
  };

  // Deduplicate identical (title, artist) across sources, preferring higher plays.
  const seen = new Map();
  for (const t of items) {
    const k = `${normKey(t.title)}|${normKey(t.artist)}`;
    const prev = seen.get(k);
    if (!prev || (t.plays || 0) > (prev.plays || 0)) {
      seen.set(k, t);
    }
  }
  const unique = [...seen.values()];

  const trending = [];
  const newRel = [];
  const rest = [];

  for (const t of unique) {
    const isFresh = t.ageDays != null && t.ageDays <= 365;
    if (t.bucket === 'new') {
      newRel.push({ ...t, bucket: 'new' });
    } else if (t.bucket === 'trending' || (t.source !== 'local' && (t.plays || 0) >= 5000 && !isFresh)) {
      trending.push({ ...t, bucket: 'trending' });
    } else if (isFresh && t.source !== 'local') {
      newRel.push({ ...t, bucket: 'new' });
    } else {
      rest.push({ ...t, bucket: '' });
    }
  }

  trending.sort((a, b) => (titleHit(b) - titleHit(a)) || ((b.plays || 0) - (a.plays || 0)));
  newRel.sort((a, b) => ((a.ageDays ?? 999) - (b.ageDays ?? 999)) || ((b.plays || 0) - (a.plays || 0)));
  rest.sort((a, b) => (titleHit(b) - titleHit(a)) || ((b.plays || 0) - (a.plays || 0)));

  return [...trending, ...newRel, ...rest];
}

async function searchAll(q, enabled) {
  const names = ORDER.filter(s => enabled[s] && Sources[s].ads === false);
  const res = await Promise.allSettled(names.map(s => Sources[s].search(q)));
  const errors = [];
  const items = [];
  res.forEach((r, i) => {
    if (r.status === 'fulfilled') items.push(...r.value);
    else errors.push(`${Sources[names[i]].label}: ${r.reason}`);
  });
  return { items: rankResults(items, q), errors };
}

async function discoverTracks(enabled) {
  if (discoverCache && discoverCache.exp > Date.now()) return discoverCache.items;
  let items = [];
  if (enabled.youtube) {
    try {
      const list = await window.__TAURI__.core.invoke('yt_discover');
      items = list.map(t => ({
        id: 'yt:' + t.id, source: 'youtube', title: t.title, artist: t.artist, cover: t.cover,
        ytid: t.id, plays: t.plays || 0, ageDays: t.age_days ?? null, bucket: t.bucket || 'trending',
      }));
    } catch { /* fallback below */ }
  }
  if (!items.length && enabled.audius) {
    try {
      const b = await audiusBase();
      const { data } = await getJson(`${b}/v1/tracks/trending?limit=12&app_name=${APP_NAME}`);
      items = (data || []).map(t => ({
        id: 'audius:' + t.id, source: 'audius', title: t.title, artist: t.user?.name || '',
        cover: t.artwork?.['150x150'] || '', aid: t.id,
        plays: Number(t.play_count) || 0,
        ageDays: ageDaysFromIso(t.release_date || t.created_at),
        bucket: 'trending',
      }));
    } catch { /* ignore */ }
  }
  if (items.length) discoverCache = { items, exp: Date.now() + 10 * 60_000 };
  return items;
}

function prefetchTrack(t) {
  if (!t || t.source !== 'youtube') return;
  const hit = ytUrlCache.get(t.ytid);
  if ((hit && hit.exp > Date.now()) || ytInFlight.has(t.ytid)) return;
  Sources.youtube.url(t, false).catch(() => {});
}

// Same song from another source, used when the current source fails to play.
async function findAlternative(track, enabled) {
  for (const s of ORDER) {
    if (s === track.source || !enabled[s]) continue;
    try {
      const hit = (await Sources[s].search(`${track.title} ${track.artist}`.trim()))[0]
        || (await Sources[s].search(track.title))[0];
      if (hit) return hit;
    } catch { /* try next source */ }
  }
  return null;
}
