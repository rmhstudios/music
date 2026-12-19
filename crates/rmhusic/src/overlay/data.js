// Music data, asked of the page's own player.
//
// Apple's page carries its own MusicKit instance, signed in as you. These
// helpers ask that instance for catalog, library and editorial data, the same
// requests Apple's page makes for its own screens; rMhusic never sees or
// stores a token. Everything comes back through `norm` as one item shape.

  class ApiError extends Error {
    constructor(status, message) {
      super(message);
      this.status = status;
    }
  }

  const authorized = () => {
    try {
      const p = player();
      return !!(p && p.isAuthorized);
    } catch (_) {
      return false;
    }
  };
  const sf = () => {
    try {
      const p = player();
      const s = p && (p.storefrontId || p.storefrontCountryCode);
      return typeof s === 'string' && /^[a-z]{2}$/i.test(s) ? s.toLowerCase() : 'us';
    } catch (_) {
      return 'us';
    }
  };

  // Wait (briefly) for Apple's player to finish loading.
  async function ready() {
    for (let i = 0; i < 100; i++) {
      const p = player();
      if (p && p.api && typeof p.api.music === 'function') return p;
      await new Promise((r) => setTimeout(r, 100));
    }
    throw new ApiError(0, 'Apple Music hasn’t finished loading. Try again in a moment.');
  }

  async function call(path, params, opts) {
    const p = await ready();
    let r;
    try {
      r = await p.api.music(path, params || {}, opts);
    } catch (e) {
      const status = (e && (e.status || (e.response && e.response.status))) || 0;
      throw new ApiError(status, (e && e.message) || 'Apple Music didn’t answer.');
    }
    const j = r && (r.data !== undefined ? r.data : r.json);
    if (j && Array.isArray(j.errors) && j.errors.length) {
      const e0 = j.errors[0] || {};
      const status = Number(e0.status) || 0;
      if (status === 401 || status === 403) throw new ApiError(status, authorized() ? 'Apple Music refused that request.' : 'Sign in to Apple Music to see this.');
      throw new ApiError(status, e0.detail || e0.title || 'Apple Music returned an error.');
    }
    return j || {};
  }
  const write = (method, path, params, body) =>
    call(path, params, { method, body: body === undefined ? undefined : JSON.stringify(body), headers: { 'Content-Type': 'application/json' } });

  // Short-lived cache, so Back is instant. Library entries are dropped after
  // any change to the library.
  const cache = new Map();
  async function cached(key, ms, fn) {
    const hit = cache.get(key);
    if (hit && Date.now() - hit.at < ms) return hit.value;
    const value = await fn();
    cache.set(key, { at: Date.now(), value });
    if (cache.size > 80) cache.delete(cache.keys().next().value);
    return value;
  }
  const forget = (prefix) => {
    for (const k of Array.from(cache.keys())) if (k.startsWith(prefix)) cache.delete(k);
  };

  // Follow `next` links until there are no more (or `max` items).
  async function allPages(path, params, { max = 5000, onPage } = {}) {
    let out = [];
    let r = await call(path, params);
    for (;;) {
      out = out.concat(r.data || []);
      if (onPage) onPage(out, r);
      if (!r.next || out.length >= max) break;
      r = await call(r.next);
    }
    return out;
  }

  // --- Items --------------------------------------------------------------------

  const KIND = {
    songs: 'song', albums: 'album', playlists: 'playlist', artists: 'artist', stations: 'station',
    'music-videos': 'video', 'uploaded-videos': 'video', curators: 'curator', 'apple-curators': 'curator',
    'record-labels': 'curator', 'music-movies': 'video',
  };

  function artUrl(art, size, crop) {
    if (!art || typeof art.url !== 'string') return '';
    const px = Math.round(size * Math.min(2, window.devicePixelRatio || 1));
    const u = art.url
      .replace('{w}', px)
      .replace('{h}', crop === 'wide' ? Math.round(px * 0.5625) : px)
      .replace('{c}', crop === 'wide' ? 'sr' : crop === 'round' ? 'cc' : 'bb')
      .replace('{f}', 'jpg');
    return safeImage(u);
  }
  const safeImage = (u) => (typeof u === 'string' && /^https:\/\/[a-z0-9.-]+\.mzstatic\.com\//i.test(u) ? u : '');

  const catalogOf = (r) => {
    const c = r && r.relationships && r.relationships.catalog && r.relationships.catalog.data;
    return c && c[0];
  };

  function norm(r) {
    if (!r || typeof r !== 'object' || !r.type) return null;
    const at = r.attributes || {};
    const library = r.type.startsWith('library-');
    const base = library ? r.type.slice(8) : r.type;
    const kind = KIND[base];
    if (!kind) return null;
    const cat = catalogOf(r);
    const pp = at.playParams || {};
    const notes = at.editorialNotes || {};
    let subtitle = '';
    if (kind === 'song' || kind === 'album' || kind === 'video') subtitle = at.artistName || '';
    else if (kind === 'playlist') subtitle = at.curatorName || (library ? 'Playlist' : '');
    else if (kind === 'station') subtitle = notes.tagline || notes.short || 'Station';
    else if (kind === 'artist') subtitle = (at.genreNames || [])[0] || '';
    else if (kind === 'curator') subtitle = at.kind === 'Show' ? 'Show' : 'Curator';
    return {
      id: String(r.id),
      type: r.type,
      kind,
      library,
      title: String(at.name || at.title || ''),
      subtitle: String(subtitle),
      artist: String(at.artistName || ''),
      album: String(at.albumName || ''),
      artwork: at.artwork || (cat && cat.attributes && cat.attributes.artwork) || null,
      duration: (at.durationInMillis || 0) / 1000,
      explicit: at.contentRating === 'explicit',
      track: at.trackNumber || 0,
      disc: at.discNumber || 1,
      date: at.releaseDate || at.dateAdded || '',
      url: typeof at.url === 'string' ? at.url : (cat && cat.attributes && cat.attributes.url) || '',
      catalogId: library ? String(pp.catalogId || (cat && cat.id) || '') : String(r.id),
      playable: !!at.playParams,
      live: !!at.isLive,
      raw: r,
    };
  }
  const norms = (list) => (Array.isArray(list) ? list.map(norm).filter(Boolean) : []);

  // An <img> in a square (or round / wide) frame, with Apple's background
  // colour while it loads and an icon when there is no artwork.
  function artEl(item, size, opts = {}) {
    const a = item && item.artwork;
    const box = h('div.art' + (opts.round ? '.round' : ''));
    if (opts.wide) box.style.aspectRatio = '16 / 10';
    if (a && /^[0-9a-f]{6}$/i.test(a.bgColor || '')) box.style.background = '#' + a.bgColor;
    const u = artUrl(a, size, opts.round ? 'round' : opts.wide ? 'wide' : '');
    if (u) {
      const img = h('img', { alt: '', loading: opts.eager ? 'eager' : 'lazy', decoding: 'async', draggable: 'false' });
      img.onload = () => img.classList.add('ok');
      img.onerror = () => img.remove();
      img.src = u;
      box.append(img);
    } else {
      const icon = { song: ICON.note, album: ICON.album, playlist: ICON.playlist, artist: ICON.artist, station: ICON.radio, video: ICON.video }[item && item.kind] || ICON.note;
      box.append(h('div.ph', { html: icon }));
    }
    return box;
  }

  // --- Library and ratings ---------------------------------------------------

  const plural0 = (kind) => ({ song: 'songs', album: 'albums', playlist: 'playlists', video: 'music-videos', station: 'stations', artist: 'artists' }[kind]);

  async function addToLibrary(item) {
    const type = plural0(item.kind);
    if (!type || item.library) return;
    await write('POST', '/v1/me/library', { [`ids[${type}]`]: item.catalogId || item.id });
    forget('lib');
    toast(`Added “${item.title}” to your library`);
  }

  async function removeFromLibrary(item, libraryId) {
    const type = plural0(item.kind);
    const id = libraryId || (item.library ? item.id : '');
    if (!type || !id) return;
    await write('DELETE', `/v1/me/library/${type}/${encodeURIComponent(id)}`);
    forget('lib');
    toast(`Removed “${item.title}” from your library`);
  }

  // The library copy of a catalog item, if you have one.
  async function inLibrary(item) {
    if (item.library) return item.id;
    const type = plural0(item.kind);
    if (!authorized() || !type || !['songs', 'albums', 'playlists', 'music-videos'].includes(type)) return '';
    try {
      const r = await call(`/v1/catalog/${sf()}/${type}/${encodeURIComponent(item.id)}/library`);
      const d = (r.data || [])[0];
      return d ? String(d.id) : '';
    } catch (_) {
      return '';
    }
  }

  const ratingPath = (item) => {
    const type = plural0(item.kind);
    if (!type || item.kind === 'artist') return '';
    return `/v1/me/ratings/${item.library ? 'library-' + type : type}/${encodeURIComponent(item.id)}`;
  };
  async function ratingOf(item) {
    const path = ratingPath(item);
    if (!path || !authorized()) return 0;
    try {
      const r = await call(path);
      const d = (r.data || [])[0];
      return (d && d.attributes && d.attributes.value) || 0;
    } catch (_) {
      return 0;
    }
  }
  async function setRating(item, value) {
    const path = ratingPath(item);
    if (!path) return;
    if (value) await write('PUT', path, {}, { type: 'rating', attributes: { value } });
    else await write('DELETE', path);
    toast(value === 1 ? `Loved “${item.title}”` : value === -1 ? 'Got it: suggesting less like this' : 'Removed your rating');
  }

  // The songs in an album or playlist (or just the song).
  async function tracksOf(item) {
    if (item.kind === 'song' || item.kind === 'video') return [item];
    const base = item.library ? `/v1/me/library/${plural0(item.kind)}/${encodeURIComponent(item.id)}` : `/v1/catalog/${sf()}/${plural0(item.kind)}/${encodeURIComponent(item.id)}`;
    if (item.kind === 'album' || item.kind === 'playlist') return norms(await allPages(base + '/tracks', { limit: item.library ? 100 : 300 }, { max: 1000 }));
    return [];
  }

  async function libraryPlaylists() {
    return cached('lib:playlists', 60000, async () => norms(await allPages('/v1/me/library/playlists', { limit: 100 }, { max: 1000 })));
  }

  async function addToPlaylist(playlist, items) {
    const songs = [];
    for (const it of items) for (const t of await tracksOf(it)) songs.push(t);
    if (!songs.length) return;
    const data = songs.map((s) => ({ id: s.id, type: s.library ? 'library-songs' : s.kind === 'video' ? 'music-videos' : 'songs' }));
    await write('POST', `/v1/me/library/playlists/${encodeURIComponent(playlist.id)}/tracks`, {}, { data });
    forget('lib');
    forget('pl:' + playlist.id);
    toast(songs.length === 1 ? `Added to “${playlist.title}”` : `Added ${plural(songs.length, 'song')} to “${playlist.title}”`);
  }

  async function createPlaylist(name, description, items) {
    const songs = [];
    for (const it of items || []) for (const t of await tracksOf(it)) songs.push(t);
    const body = { attributes: { name, description: description || '' } };
    if (songs.length) body.relationships = { tracks: { data: songs.map((s) => ({ id: s.id, type: s.library ? 'library-songs' : 'songs' })) } };
    const r = await write('POST', '/v1/me/library/playlists', {}, body);
    forget('lib');
    refreshSidebar();
    const made = norm((r.data || [])[0]);
    toast(`Made “${name}”`);
    return made;
  }

  // Album and artist of a song, looked up when asked for.
  async function related(item, rel) {
    const type = item.library ? 'library-' + plural0(item.kind) : plural0(item.kind);
    const base = item.library ? `/v1/me/library/${plural0(item.kind)}` : `/v1/catalog/${sf()}/${plural0(item.kind)}`;
    const inline = item.raw && item.raw.relationships && item.raw.relationships[rel] && item.raw.relationships[rel].data;
    if (inline && inline.length) return norm(inline[0]);
    const r = await call(`${base}/${encodeURIComponent(item.id)}/${rel}`).catch(() => null);
    let found = r && norm((r.data || [])[0]);
    // Library songs often have no library album; fall back to the catalog.
    if (!found && item.library && item.catalogId && type) {
      const c = await call(`/v1/catalog/${sf()}/${plural0(item.kind)}/${encodeURIComponent(item.catalogId)}/${rel}`).catch(() => null);
      found = c && norm((c.data || [])[0]);
    }
    return found;
  }

  // Lyrics, as lines with times when Apple has them synced.
  async function lyricsFor(catalogId) {
    if (!catalogId) return null;
    const r = await call(`/v1/catalog/${sf()}/songs/${encodeURIComponent(catalogId)}/lyrics`);
    const ttml = (((r.data || [])[0] || {}).attributes || {}).ttml;
    if (typeof ttml !== 'string') return null;
    const doc = new DOMParser().parseFromString(ttml, 'application/xml');
    if (doc.querySelector('parsererror')) return null;
    const time = (s) => {
      if (!s) return null;
      const parts = String(s).replace(/s$/, '').split(':').map(Number);
      if (parts.some((x) => !isFinite(x))) return null;
      return parts.reduce((acc, x) => acc * 60 + x, 0);
    };
    const tt = doc.documentElement;
    const timing = tt.getAttribute('itunes:timing') || tt.getAttributeNS('http://music.apple.com/lyric-ttml-internal', 'timing') || '';
    const lines = [];
    for (const div of Array.from(doc.getElementsByTagName('div'))) {
      const ps = Array.from(div.getElementsByTagName('p'));
      ps.forEach((p, i) => lines.push({ text: (p.textContent || '').trim(), start: time(p.getAttribute('begin')), end: time(p.getAttribute('end')), gap: i === 0 && lines.length > 0 }));
    }
    const synced = timing.toLowerCase() !== 'none' && lines.some((l) => l.start != null);
    const credit = (doc.getElementsByTagName('songwriter') || [])[0];
    const writers = Array.from(doc.getElementsByTagName('songwriter')).map((s) => s.textContent.trim()).filter(Boolean);
    return { lines: lines.filter((l) => l.text), synced, writers: writers.length ? writers : credit ? [credit.textContent] : [] };
  }

  // --- Signing in -----------------------------------------------------------------

  // Apple's sign-in opens in its own window. Say so while it's open: the
  // overlay has nothing else to show until it's done.
  async function signIn() {
    toast('Waiting for you to sign in in Apple’s window…', 120000);
    try {
      const p = await ready();
      await p.authorize();
      toast(authorized() ? 'Signed in to Apple Music.' : 'Finishing signing in…');
      authChanged();
    } catch (_) {
      toast('Sign in in Apple view, then come back.');
      setShowing(false);
    }
  }
  async function signOut() {
    try {
      const p = await ready();
      await p.unauthorize();
    } catch (_) {}
    authChanged();
  }
