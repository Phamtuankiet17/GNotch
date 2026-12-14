// Music sources. All built-in sources are ad-free; YouTube is optional (off by default) via yt-dlp.
const APP_NAME = 'GNotch';
let audiusHost = null;
const ytUrlCache = new Map(); // ytid -> { url, exp }
const ytInFlight = new Map(); // ytid -> Promise<string>

async function getJson(url) {
  // Timeout so one slow/blocked source can't freeze search on weak networks.
  const r = await fetch(url, { signal: AbortSignal.timeout(8000) });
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
      return list.map(t => ({ id: 'local:' + t.path, source: 'local', title: t.name, artist: 'Local', cover: '', path: t.path }));
    },
    async url(t) { return window.__TAURI__.core.convertFileSrc(t.path); },
  },
  youtube: {
    label: 'YouTube', ads: false,
    async search(q) {
      const list = await window.__TAURI__.core.invoke('yt_search', { query: q });
      return list.map(t => ({
        id: 'yt:' + t.id, source: 'youtube', title: t.title, artist: t.artist, cover: t.cover, ytid: t.id,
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
      const j = await getJson(`https://archive.org/advancedsearch.php?q=${query}&fl[]=identifier&fl[]=title&fl[]=creator&rows=10&output=json`);
      return (j.response?.docs || []).map(d => ({
        id: 'archive:' + d.identifier, source: 'archive',
        title: [].concat(d.title || d.identifier)[0], artist: [].concat(d.creator || '')[0],
        cover: `https://archive.org/services/img/${encodeURIComponent(d.identifier)}`, ident: d.identifier,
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

async function searchAll(q, enabled) {
  const names = ORDER.filter(s => enabled[s] && Sources[s].ads === false);
  const res = await Promise.allSettled(names.map(s => Sources[s].search(q)));
  const errors = [];
  const items = [];
  res.forEach((r, i) => {
    if (r.status === 'fulfilled') items.push(...r.value);
    else errors.push(`${Sources[names[i]].label}: ${r.reason}`);
  });
  return { items, errors };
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
