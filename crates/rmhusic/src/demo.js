// A pretend player for debug builds (RMHUSIC_DEMO=1): invented songs and an
// invented library, no audio. Lets the interface be worked on without an
// Apple Music account. Catalog and editorial requests go to the page's real
// player when it has loaded (they work signed out); library requests are
// answered here.
(() => {
  const COLORS = ['2B3A55', '5A3D2B', '23463F', '4B2E4F', '3F4A26', '5C2A2E', '2E4057', '6B4E16'];
  const ALBUMS = [
    ['Slow Weather', 'Halden Vey', 2024, ['Harbour Lights', 'Sea Wall', 'Fog Index', 'Long Way Round', 'Night Ferry', 'Salt']],
    ['Paper Lanterns', 'Mora Lune', 2023, ['Paper Lanterns', 'Ember', 'Quiet Rooms', 'Lantern Street', 'Ash and Gold']],
    ['Glasshouse', 'Northbound Tape', 2022, ['Thin Air', 'Glasshouse', 'Signal Fires', 'Static Bloom', 'Overpass', 'Last Train', 'Coda']],
    ['Low Tide Radio', 'Saffi Okoro', 2025, ['Low Tide', 'Undertow', 'Tidal Clock', 'Driftwood']],
    ['Small Hours', 'Teodor Ash', 2021, ['Lamplighter', 'Small Hours', 'Kettle Song', 'Window Seat', 'Before Dawn']],
    ['Wide Fields', 'Corin Bay', 2024, ['Wide Fields', 'Hay Bales', 'County Line', 'Open Gate', 'Barn Light', 'Evening Field']],
    ['Copper Season', 'Halden Vey', 2021, ['Copper', 'Rust Belt', 'Autumn Wire', 'Old Signals']],
    ['Velvet Engine', 'The Marlowe Set', 2020, ['Velvet Engine', 'Chrome Hearts Club', 'Overdrive Lullaby', 'Pistons', 'Garage Hymn']],
  ];
  const art = (i) => ({ bgColor: COLORS[i % COLORS.length], width: 1000, height: 1000 });
  const songs = [];
  const albums = ALBUMS.map(([name, artist, yr, titles], ai) => {
    const id = 'l.demo' + ai;
    const tracks = titles.map((t, ti) => {
      const s = {
        id: `i.demo${ai}_${ti}`, type: 'library-songs',
        attributes: { name: t, artistName: artist, albumName: name, trackNumber: ti + 1, discNumber: 1, durationInMillis: (170 + ((ai * 37 + ti * 23) % 120)) * 1000, artwork: art(ai), playParams: { id: `i.demo${ai}_${ti}`, kind: 'song', isLibrary: true, catalogId: `demo${ai}_${ti}` }, releaseDate: `${yr}-05-0${(ai % 8) + 1}`, contentRating: ai === 7 && ti === 1 ? 'explicit' : undefined },
      };
      songs.push(s);
      return s;
    });
    return { id, type: 'library-albums', attributes: { name, artistName: artist, artwork: art(ai), playParams: { id, kind: 'album', isLibrary: true }, trackCount: tracks.length, releaseDate: `${yr}-05-01`, dateAdded: `2026-${String(12 - ai).padStart(2, '0')}-01T10:00:00Z`, genreNames: ['Alternative'] }, tracks };
  });
  const artistNames = Array.from(new Set(ALBUMS.map((a) => a[1])));
  const artists = artistNames.map((n, i) => ({ id: 'r.demo' + i, type: 'library-artists', attributes: { name: n } }));
  const playlists = [
    { id: 'p.demo0', type: 'library-playlists', attributes: { name: 'Late trains', canEdit: true, description: { standard: 'Night-time music for long journeys.' }, playParams: { id: 'p.demo0', kind: 'playlist', isLibrary: true }, dateAdded: '2026-11-02T10:00:00Z' }, tracks: [songs[0], songs[10], songs[20], songs[4], songs[15]] },
    { id: 'p.demo1', type: 'library-playlists', attributes: { name: 'Sunday, slowly', canEdit: true, playParams: { id: 'p.demo1', kind: 'playlist', isLibrary: true }, dateAdded: '2026-10-02T10:00:00Z' }, tracks: [songs[7], songs[2], songs[25]] },
    { id: 'p.demo2', type: 'library-playlists', attributes: { name: 'Focus, no words', canEdit: true, playParams: { id: 'p.demo2', kind: 'playlist', isLibrary: true }, dateAdded: '2026-09-02T10:00:00Z' }, tracks: [] },
  ];
  const ratings = new Map();
  const strip = (r) => ({ id: r.id, type: r.type, attributes: r.attributes });
  const page = (list, path, q) => {
    const limit = Math.min(100, Number(q.limit) || 25);
    const offset = Number(q.offset) || 0;
    const data = list.slice(offset, offset + limit).map(strip);
    const out = { data, meta: { total: list.length } };
    if (offset + limit < list.length) out.next = `${path}?offset=${offset + limit}`;
    return out;
  };
  const err = (status, title) => ({ errors: [{ status: String(status), title, detail: title }] });

  const LYRICS = ['Harbour lights are low tonight', 'Every boat comes home', 'I count the ropes along the wall', 'And wait for you alone', '', 'The fog rolls in, the bells are slow', 'The water keeps the time', 'I leave a lamp for you to find', 'Along the waterline'];
  const ttml = () => {
    let t = 12;
    const ps = LYRICS.map((l) => {
      if (!l) return '</div><div>';
      const p = `<p begin="${t.toFixed(3)}" end="${(t + 3.6).toFixed(3)}">${l}</p>`;
      t += 4;
      return p;
    }).join('');
    return `<tt xmlns="http://www.w3.org/ns/ttml" xmlns:itunes="http://music.apple.com/lyric-ttml-internal" itunes:timing="Line"><head><metadata><iTunesMetadata xmlns="http://music.apple.com/lyric-ttml-internal"><songwriters><songwriter>Halden Vey</songwriter></songwriters></iTunesMetadata></metadata></head><body><div>${ps}</div></body></tt>`;
  };

  const real = () => {
    try {
      const mk = window.MusicKit && window.MusicKit.getInstance && window.MusicKit.getInstance();
      return mk && mk.api;
    } catch (_) {
      return null;
    }
  };

  function answer(path, q, method, body) {
    const m = /^\/v1\/me\/(.*)$/.exec(path);
    if (/\/v1\/catalog\/[a-z]{2}\/songs\/i\.demo/.test(path) || /\/lyrics$/.test(path) && /demo/.test(path)) return { data: [{ attributes: { ttml: ttml() } }] };
    if (/\/v1\/catalog\/[a-z]{2}\/[a-z-]+\/[^/]+\/library$/.test(path)) return { data: [] };
    if (!m) return null;
    const rest = m[1];
    let r;
    if (method === 'POST' && rest === 'library') return {};
    if ((r = /^ratings\/([a-z-]+)\/(.+)$/.exec(rest))) {
      if (method === 'PUT') ratings.set(r[2], (body && body.attributes && body.attributes.value) || 0);
      if (method === 'DELETE') ratings.delete(r[2]);
      return ratings.has(r[2]) ? { data: [{ id: r[2], type: 'rating', attributes: { value: ratings.get(r[2]) } }] } : err(404, 'Not found');
    }
    if (rest === 'library/albums') return page(albums, '/v1/me/library/albums', q);
    if ((r = /^library\/albums\/([^/]+)(\/tracks)?$/.exec(rest))) {
      const a = albums.find((x) => x.id === r[1]);
      if (!a) return err(404, 'Not found');
      if (r[2]) return page(a.tracks, path, q);
      return { data: [Object.assign(strip(a), { relationships: { tracks: { data: a.tracks.map(strip) }, artists: { data: [strip(artists[artistNames.indexOf(a.attributes.artistName)])] } } })] };
    }
    if (rest === 'library/songs') return page(songs, '/v1/me/library/songs', q);
    if (rest === 'library/artists') return page(artists, '/v1/me/library/artists', q);
    if ((r = /^library\/artists\/([^/]+)(\/albums)?$/.exec(rest))) {
      const a = artists.find((x) => x.id === r[1]);
      if (!a) return err(404, 'Not found');
      if (r[2]) return page(albums.filter((x) => x.attributes.artistName === a.attributes.name), path, q);
      return { data: [strip(a)] };
    }
    if (rest === 'library/playlists') {
      if (method === 'POST') {
        const id = 'p.demo' + playlists.length;
        const tr = ((body && body.relationships && body.relationships.tracks && body.relationships.tracks.data) || []).map((t) => songs.find((s) => s.id === t.id)).filter(Boolean);
        const pl = { id, type: 'library-playlists', attributes: { name: body.attributes.name, canEdit: true, description: { standard: body.attributes.description || '' }, playParams: { id, kind: 'playlist', isLibrary: true } }, tracks: tr };
        playlists.push(pl);
        return { data: [strip(pl)] };
      }
      return page(playlists, '/v1/me/library/playlists', q);
    }
    if ((r = /^library\/playlists\/([^/]+)(\/tracks)?$/.exec(rest))) {
      const p = playlists.find((x) => x.id === r[1]);
      if (!p) return err(404, 'Not found');
      if (r[2] && method === 'POST') {
        for (const t of (body && body.data) || []) {
          const s = songs.find((x) => x.id === t.id);
          if (s) p.tracks.push(s);
        }
        return {};
      }
      if (r[2]) return p.tracks.length ? page(p.tracks, path, q) : err(404, 'Not found');
      return { data: [strip(p)] };
    }
    if (rest === 'library/recently-added') return page(albums.slice().concat(playlists.slice(0, 1)), '/v1/me/library/recently-added', q);
    if (rest === 'library/music-videos') return { data: [] };
    if (rest === 'library/search') {
      const t = String(q.term || '').toLowerCase();
      const f = (list) => ({ data: list.filter((x) => (x.attributes.name + ' ' + (x.attributes.artistName || '')).toLowerCase().includes(t)).slice(0, 25).map(strip) });
      return { results: { 'library-songs': f(songs), 'library-albums': f(albums), 'library-artists': f(artists), 'library-playlists': f(playlists) } };
    }
    if (rest.startsWith('recent/played')) return { data: [albums[1], playlists[0], albums[4], albums[2]].map(strip) };
    if (rest.startsWith('history/heavy-rotation')) return { data: [albums[0], albums[5], albums[3]].map(strip) };
    if (rest.startsWith('recommendations')) {
      return { data: [
        { id: 'rec1', type: 'personal-recommendation', attributes: { title: { stringForDisplay: 'Made for you' } }, relationships: { contents: { data: playlists.map(strip) } } },
        { id: 'rec2', type: 'personal-recommendation', attributes: { title: { stringForDisplay: 'Because you listened to Halden Vey' } }, relationships: { contents: { data: [albums[6], albums[2], albums[7], albums[3]].map(strip) } } },
      ] };
    }
    return err(404, 'Not found');
  }

  const api = {
    async music(path, params, opts) {
      const [p, qs] = String(path).split('?');
      const q = Object.assign(Object.fromEntries(new URLSearchParams(qs || '')), params || {});
      const method = (opts && opts.method) || 'GET';
      const body = opts && opts.body ? (typeof opts.body === 'string' ? JSON.parse(opts.body) : opts.body) : undefined;
      await new Promise((r) => setTimeout(r, 120));
      const mine = answer(p, q, method, body);
      if (mine) return { data: mine };
      const r = real();
      if (r) return r.music(path, params, opts);
      return { data: err(503, 'Apple Music hasn’t loaded') };
    },
  };

  // The player.
  const asItem = (s) => {
    const at = s.attributes || {};
    return { id: s.id, type: 'song', title: at.name, artistName: at.artistName, albumName: at.albumName, playbackDuration: at.durationInMillis || 200000, artwork: at.artwork, attributes: at, playParams: at.playParams || { id: s.id, kind: 'song' } };
  };
  let items = albums[0].tracks.map(asItem);
  let index = 0;
  let playing = true;
  let pos = 84;
  let at = Date.now();
  const now = () => (playing ? pos + (Date.now() - at) / 1000 : pos);
  async function resolve(desc) {
    const r = real();
    const cat = async (path) => {
      if (!r) return [];
      const j = (await r.music(path)).data;
      const d = (j.data || [])[0];
      return d && d.relationships && d.relationships.tracks ? d.relationships.tracks.data : (j.data || []);
    };
    if (desc.album) {
      const a = albums.find((x) => x.id === desc.album);
      return a ? a.tracks : cat(`/v1/catalog/us/albums/${desc.album}?include=tracks`);
    }
    if (desc.playlist) {
      const p = playlists.find((x) => x.id === desc.playlist);
      return p ? p.tracks : cat(`/v1/catalog/us/playlists/${desc.playlist}?include=tracks`);
    }
    const ids = desc.songs || (desc.song ? [desc.song] : []);
    if (ids.length) {
      const mine = ids.map((id) => songs.find((s) => s.id === id)).filter(Boolean);
      if (mine.length) return mine;
      return cat(`/v1/catalog/us/songs?ids=${ids.slice(0, 100).join(',')}`);
    }
    if (desc.station) return [{ id: desc.station, type: 'stations', attributes: { name: 'Demo station', artistName: 'rMhusic', durationInMillis: 3600000, artwork: art(3) } }];
    return [];
  }
  const p = {
    isAuthorized: true,
    storefrontId: 'us',
    shuffleMode: 0,
    repeatMode: 0,
    volume: 0.8,
    autoplayEnabled: true,
    api,
    get isPlaying() { return playing; },
    get nowPlayingItem() { return items[index]; },
    get currentPlaybackTime() { return Math.min(now(), (items[index] || {}).playbackDuration / 1000 || 0); },
    queue: { get items() { return items; }, get position() { return index; }, get length() { return items.length; }, remove(i) { if (i > index) items.splice(i, 1); } },
    addEventListener() {},
    authorize() { return Promise.resolve('demo'); },
    unauthorize() { return Promise.resolve(); },
    play() { pos = now(); at = Date.now(); playing = true; },
    pause() { pos = now(); playing = false; },
    stop() { p.pause(); },
    skipToNextItem() { index = (index + 1) % items.length; pos = 0; at = Date.now(); },
    skipToPreviousItem() { if (now() > 3) { pos = 0; at = Date.now(); return; } index = (index + items.length - 1) % items.length; pos = 0; at = Date.now(); },
    seekToTime(t) { pos = t; at = Date.now(); },
    changeToMediaAtIndex(i) { index = i; pos = 0; at = Date.now(); },
    async setQueue(desc) {
      const list = (await resolve(desc)).map(asItem);
      if (!list.length) throw new Error('nothing to play');
      if (p.shuffleMode) list.sort(() => Math.random() - 0.5);
      items = list;
      index = Math.min(list.length - 1, desc.startWith || 0);
      pos = 0;
      at = Date.now();
      playing = true;
    },
    async setStationQueue(desc) {
      return p.setQueue({ station: 'ra.demo-' + Object.values(desc)[0] });
    },
    async playNext(desc) { items.splice(index + 1, 0, ...(await resolve(desc)).map(asItem)); },
    async playLater(desc) { items.push(...(await resolve(desc)).map(asItem)); },
  };
  // Move on at the end of a song.
  setInterval(() => {
    const cur = items[index];
    if (playing && cur && now() >= cur.playbackDuration / 1000) {
      if (p.repeatMode === 1) { pos = 0; at = Date.now(); }
      else p.skipToNextItem();
    }
  }, 500);
  window.__rmhusicDemo = p;
})();
