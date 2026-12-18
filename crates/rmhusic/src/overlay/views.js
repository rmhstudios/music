// The pages: Home, New, Radio, Charts, Search, the Library, and album,
// artist, playlist, curator and "See all" pages.

  // --- Building blocks ----------------------------------------------------------------

  function openItem(item) {
    if (!item) return;
    switch (item.kind) {
      case 'album': return go('album', { id: item.id, library: item.library });
      case 'playlist': return go('playlist', { id: item.id, library: item.library });
      case 'artist': return go('artist', { id: item.id, library: item.library });
      case 'curator': return go('curator', { id: item.id, type: item.type });
      case 'song': return playSongs([item]);
      default: return playItem(item);
    }
  }

  // Activate on click and on Enter / Space, for things that aren't <button>s
  // because they hold buttons.
  function activate(el, f) {
    el.addEventListener('click', (e) => {
      if (e.target.closest('button') && e.target.closest('button') !== el) return;
      f(e);
    });
    el.addEventListener('keydown', (e) => {
      if ((e.key === 'Enter' || e.key === ' ') && e.target === el) {
        e.preventDefault();
        f(e);
      }
    });
    return el;
  }

  function card(item, ctx) {
    const round = item.kind === 'artist';
    const wide = item.kind === 'video';
    const c = h('div.card' + (round ? '.round' : ''), { role: 'link', tabindex: '0', 'aria-label': item.title + (item.subtitle ? ', ' + item.subtitle : '') });
    const art = artEl(item, wide ? 320 : 220, { round, wide });
    if (item.kind !== 'artist' && item.kind !== 'curator') {
      const playBtn = h('button.chip.play', { 'aria-label': `Play ${item.title}`, html: ICON.play, onclick: (e) => { e.stopPropagation(); item.kind === 'song' ? playSongs([item]) : playItem(item); } });
      const more = h('button.chip', { 'aria-label': `More for ${item.title}`, html: ICON.more });
      more.addEventListener('click', (e) => {
        e.stopPropagation();
        const r = more.getBoundingClientRect();
        itemMenu(item, more, r.left, r.bottom + 6, ctx);
      });
      art.append(h('div.hov', null, playBtn, more));
    }
    c.append(art, h('div.t', { text: item.title }));
    if (item.subtitle) c.append(h('div.s', { text: item.subtitle }));
    activate(c, () => openItem(item));
    return withMenu(c, item, ctx);
  }

  // Large editorial cards (the top of New, live radio...).
  function featureCard(f) {
    const c = h('div.feature', { role: 'link', tabindex: '0', 'aria-label': f.title });
    c.append(artEl({ artwork: f.artwork, kind: f.item.kind }, 400, { wide: true }));
    if (f.kicker) c.append(h('div.kicker', { text: f.kicker }));
    c.append(h('div.t', { text: f.title }));
    if (f.sub) c.append(h('div.sub', { text: f.sub }));
    activate(c, () => openItem(f.item));
    return withMenu(c, f.item);
  }

  function explicitBadge(item) {
    return item.explicit ? h('span.badge', { title: 'Explicit', 'aria-label': 'Explicit', text: 'E' }) : null;
  }

  // One song in a list. `opts.number` (album track numbers) or `opts.art`.
  function songRow(item, index, list, opts = {}) {
    const lead = opts.art ? artEl(item, 56) : h('span', { text: String(opts.number != null ? opts.number : index + 1) });
    const meta = h('span.meta', null, h('span.t', null, item.title, explicitBadge(item)));
    if (opts.artist !== false && item.artist) meta.append(h('span.a', { text: item.artist }));
    const row = h('div.track', { role: 'button', tabindex: '0', 'aria-label': `Play ${item.title}${item.artist ? ' by ' + item.artist : ''}`, 'data-id': item.id, 'data-cid': item.catalogId || '' },
      h('span.n', null, lead), meta,
      opts.album ? h('span.al', { text: item.album }) : null,
      opts.time === false ? null : h('span.d', { text: item.duration ? fmt(item.duration) : '' }),
      moreButton(item, opts.ctx));
    if (!item.playable) row.style.opacity = '.45';
    activate(row, () => (opts.onPlay ? opts.onPlay(index) : playSongs(list, index)));
    withMenu(row, item, opts.ctx);
    return row;
  }

  // Render a long list a chunk at a time as it scrolls into view.
  function chunked(container, items, make, size = 150) {
    let at = 0;
    const sentinel = h('div.sentinel');
    const more = () => {
      const end = Math.min(items.length, at + size);
      const frag = document.createDocumentFragment();
      for (; at < end; at++) {
        const el = make(items[at], at);
        if (el) frag.append(el);
      }
      container.append(frag);
      if (at < items.length) container.append(sentinel);
      else sentinel.remove();
    };
    const io = new IntersectionObserver((es) => {
      if (es.some((e) => e.isIntersecting) && container.isConnected) more();
      if (!container.isConnected) io.disconnect();
    }, { root: $('main'), rootMargin: '1200px' });
    io.observe(sentinel);
    more();
    return container;
  }

  function trackList(items, opts = {}) {
    const cls = ['div.tracks', opts.art ? 'with-art' : '', opts.album ? 'with-album' : ''].filter(Boolean).join('.');
    const box = h(cls);
    const discs = new Set(items.map((t) => t.disc)).size > 1;
    let lastDisc = null;
    chunked(box, items, (t, i) => {
      const frag = document.createDocumentFragment();
      if (opts.discs && discs && t.disc !== lastDisc) {
        lastDisc = t.disc;
        frag.append(h('div.disc', { text: `Disc ${t.disc}` }));
      }
      frag.append(songRow(t, i, items, Object.assign({}, opts, { number: opts.numbers ? t.track || i + 1 : undefined })));
      return frag;
    });
    requestAnimationFrame(paintPlaying);
    return box;
  }

  function shelf(title, body, seeAll) {
    const header = h('header', null, h('h2.h2', { text: title }));
    if (seeAll) header.append(h('button.more', { text: 'See all', onclick: seeAll }));
    return h('section.shelf', null, title ? header : null, body);
  }
  const rail = (items, ctx) => h('div.rail', null, items.map((i) => card(i, ctx)));
  const songRail = (items) => h('div.rail.songs', null, items.map((s, i) => songRow(s, i, items, { art: true, time: false })));
  const grid = (items, ctx) => h('div.grid', null, items.map((i) => card(i, ctx)));

  // A shelf for a list of items: songs as a song rail, the rest as cards.
  function itemsShelf(title, items, seeAll, ctx) {
    if (!items.length) return null;
    const songs = items.filter((i) => i.kind === 'song').length;
    return shelf(title, songs > items.length / 2 ? songRail(items.filter((i) => i.kind === 'song')) : rail(items, ctx), seeAll);
  }

  function head(eyebrow, title, ...right) {
    return h('div.head', null, h('div.hgroup', null, eyebrow ? h('span.eyebrow', { text: eyebrow }) : null, h('h1.h1', { text: title })), right.length ? h('div.row-actions', null, right) : null);
  }

  function loadingBlock() {
    return h('div.loading', { 'aria-label': 'Loading' },
      h('div.sk', { style: 'height:40px;width:260px' }),
      h('div', { style: 'display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:22px' },
        Array.from({ length: 10 }, () => h('div', null, h('div.sk', { style: 'aspect-ratio:1' }), h('div.sk', { style: 'height:12px;margin-top:10px;width:70%' })))));
  }

  function emptyState(title, text, actions) {
    return h('div.empty', null, h('span.dot', { style: 'width:16px;height:16px' }), h('h2', { text: title }), text ? h('p', { text }) : null, actions ? h('div.row-actions', null, actions) : null);
  }

  function errorState(e, retry) {
    const needsSignIn = e && (e.status === 401 || e.status === 403) && !authorized();
    if (needsSignIn) return signInState();
    return emptyState('That didn’t load', (e && e.message) || 'Something went wrong.', [
      h('button.btn.primary', { text: 'Try again', onclick: retry }),
      h('button.btn', { text: 'Apple view', onclick: () => setShowing(false) }),
    ]);
  }

  function signInState(text) {
    return emptyState('Sign in to Apple Music', text || 'Your library, playlists and recommendations show up here once you’re signed in. Apple’s own sign-in page opens; rMhusic never sees your password.', [
      h('button.btn.primary', { html: ICON.signin, onclick: signIn }, 'Sign in'),
      h('button.btn', { text: 'Browse New', onclick: () => go('new') }),
    ]);
  }

  // A "Play / Shuffle / Add / Love / …" row for an album or playlist.
  function collectionActions(item, ctx) {
    const row = h('div.row-actions');
    row.append(
      h('button.btn.primary', { html: ICON.play, onclick: () => playItem(item) }, 'Play'),
      h('button.btn', { html: ICON.shuffle, onclick: () => playItem(item, { shuffle: true }) }, 'Shuffle'),
    );
    if (authorized() && (item.kind === 'album' || item.kind === 'playlist')) {
      let libId = item.library ? item.id : '';
      const add = h('button.btn.icon', { 'aria-label': 'Add to library', title: 'Add to library', html: ICON.plus });
      const paintAdd = () => {
        add.innerHTML = libId ? ICON.check : ICON.plus;
        add.setAttribute('aria-label', libId ? 'In your library' : 'Add to library');
        add.title = libId ? 'In your library' : 'Add to library';
        add.classList.toggle('on', !!libId);
      };
      add.addEventListener('click', async () => {
        try {
          if (libId) return toast('Already in your library. Use “…” to remove it.');
          await addToLibrary(item);
          libId = await inLibrary(item) || 'added';
          paintAdd();
        } catch (e) {
          toast(`Couldn’t add it: ${e.message}`);
        }
      });
      if (!libId) inLibrary(item).then((id) => { libId = id; paintAdd(); });
      paintAdd();
      let loved = 0;
      const love = h('button.btn.icon', { 'aria-label': 'Love', title: 'Love', html: ICON.heart });
      const paintLove = () => {
        love.innerHTML = loved === 1 ? ICON.heartOn : ICON.heart;
        love.classList.toggle('on', loved === 1);
        love.setAttribute('aria-pressed', String(loved === 1));
      };
      love.addEventListener('click', async () => {
        try {
          loved = loved === 1 ? 0 : 1;
          paintLove();
          await setRating(item, loved);
        } catch (e) {
          toast(`Couldn’t change that: ${e.message}`);
        }
      });
      ratingOf(item).then((v) => { loved = v; paintLove(); });
      row.append(add, love);
    }
    row.append(moreButton(item, ctx));
    row.lastChild.classList.add('btn', 'icon');
    row.lastChild.style.opacity = '1';
    return row;
  }

  function notesBlock(text) {
    if (!text) return null;
    const p = h('p.notes.clamp', { text });
    const more = h('button.notes-more', { text: 'More', hidden: true });
    more.addEventListener('click', () => {
      p.classList.toggle('clamp');
      more.textContent = p.classList.contains('clamp') ? 'More' : 'Less';
    });
    requestAnimationFrame(() => {
      if (p.scrollHeight > p.clientHeight + 2) more.hidden = false;
    });
    return h('div', { style: 'display:flex;flex-direction:column;gap:6px' }, p, more);
  }

  // Lists that load more as you scroll. `fetchPage(next)` returns {items, next}.
  function pagedGrid(container, first, fetchPage, ctx, make) {
    let next = first.next;
    let busy = false;
    const sentinel = h('div.sentinel');
    const add = (items) => items.forEach((i) => container.append(make ? make(i) : card(i, ctx)));
    add(first.items);
    if (!next) return container;
    const io = new IntersectionObserver(async (es) => {
      if (!container.isConnected) return io.disconnect();
      if (busy || !next || !es.some((e) => e.isIntersecting)) return;
      busy = true;
      try {
        const r = await fetchPage(next);
        next = r.next;
        add(r.items);
        if (!next) {
          io.disconnect();
          sentinel.remove();
        }
      } catch (_) {
        next = null;
        sentinel.remove();
      }
      busy = false;
    }, { root: $('main'), rootMargin: '1000px' });
    requestAnimationFrame(() => {
      container.after(sentinel);
      io.observe(sentinel);
    });
    return container;
  }

  // --- Home -----------------------------------------------------------------------

  async function viewHome(page, _, ctx) {
    ctx.title('Home');
    if (!authorized()) {
      ctx.clear();
      page.append(head('Listen', 'Home'), signInState());
      return;
    }
    const [recent, recs, heavy] = await Promise.allSettled([
      cached('home:recent', 60000, () => call('/v1/me/recent/played', { limit: 10 })),
      cached('home:recs', 300000, () => call('/v1/me/recommendations', { limit: 10 })),
      cached('home:heavy', 300000, () => call('/v1/me/history/heavy-rotation', { limit: 10 })),
    ]);
    if (!ctx.alive()) return;
    ctx.clear();
    const hour = new Date().getHours();
    page.append(head('Listen', hour < 5 ? 'Good night' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'));
    let any = false;
    const put = (s) => {
      if (s) {
        page.append(s);
        any = true;
      }
    };
    if (recent.status === 'fulfilled') put(itemsShelf('Recently played', norms(recent.value.data)));
    if (recs.status === 'fulfilled') {
      const groups = [];
      const walk = (list) => {
        for (const r of list || []) {
          const at = r.attributes || {};
          const rel = r.relationships || {};
          const title = (at.title && at.title.stringForDisplay) || (at.reason && at.reason.stringForDisplay) || '';
          if (rel.contents) groups.push({ title, items: norms(rel.contents.data) });
          if (rel.recommendations) walk(rel.recommendations.data);
        }
      };
      walk(recs.value.data);
      for (const g of groups) put(itemsShelf(g.title, g.items));
    }
    if (heavy.status === 'fulfilled') put(itemsShelf('Heavy rotation', norms(heavy.value.data)));
    if (!any) {
      const err = [recent, recs, heavy].find((x) => x.status === 'rejected');
      page.append(err ? errorState(err.reason, refreshRoute) : emptyState('Nothing here yet', 'Play some music and your recent listening and recommendations show up here.', [h('button.btn.primary', { text: 'Browse New', onclick: () => go('new') })]));
    }
  }

  // --- Editorial pages (New, Radio, genres...) ------------------------------------

  function editorialShelf(el) {
    const at = el.attributes || {};
    const rel = el.relationships || {};
    const title = at.name || at.title || '';
    if (Array.isArray(at.links) && at.links.length) {
      const chips = h('div.recent');
      for (const l of at.links) {
        const target = editorialLink(l.url);
        if (!target) continue;
        chips.append(h('button', { text: l.label, onclick: target }));
      }
      return chips.children.length ? shelf(title, chips) : null;
    }
    const roomRef = rel.room && rel.room.data && rel.room.data[0];
    const seeAll = roomRef && roomRef.href ? () => go('list', { href: roomRef.href, title: title || 'See all' }) : null;
    if (rel.contents) return itemsShelf(title, norms(rel.contents.data), seeAll);
    if (rel.children) {
      const feats = [];
      for (const child of rel.children.data || []) {
        const ca = child.attributes || {};
        const inner = child.relationships && child.relationships.contents && child.relationships.contents.data;
        const item = inner && norm(inner[0]);
        if (!item) continue;
        const ea = ca.editorialArtwork || {};
        feats.push({
          kicker: ca.designBadge || (item.kind === 'station' && item.live ? 'Live' : item.kind === 'playlist' ? 'Playlist' : ''),
          title: ca.designTag || ca.name || item.title,
          sub: ca.designTag ? item.title : item.subtitle,
          artwork: ea.subscriptionHero || ea.storeFlowcase || ca.artwork || item.artwork,
          item,
        });
      }
      if (feats.length) return shelf(title, h('div.rail.features', null, feats.map(featureCard)));
    }
    return null;
  }

  // Links in editorial pages: ones rMhusic has a page for open here.
  function editorialLink(url) {
    if (typeof url !== 'string') return null;
    if (/viewTop|charts/i.test(url)) {
      const g = /genreId=(\d+)/.exec(url);
      return () => go('charts', g && g[1] !== '34' ? { genre: g[1] } : {});
    }
    const grouping = /viewGrouping\?[^#]*\bid=(\d+)/.exec(url);
    if (grouping) return () => go('grouping', { id: grouping[1] });
    if (/^https:\/\/music\.apple\.com\//.test(url)) return () => appleView(url);
    return null;
  }

  async function viewEditorial(page, params, ctx) {
    const key = params.id ? 'id' : 'name';
    const value = params.id || params.name;
    const r = await cached(`ed:${key}:${value}:${authorized()}`, 600000, () =>
      call(`/v1/editorial/${sf()}/groupings`, { platform: 'web', [key]: value, include: 'children,contents', 'include[editorial-elements]': 'children,contents,room', extend: 'editorialArtwork,plainEditorialNotes' }));
    if (!ctx.alive()) return;
    const g = (r.data || [])[0];
    if (!g) throw new ApiError(404, 'Apple Music has nothing here right now.');
    const tabs = (g.relationships && g.relationships.tabs && g.relationships.tabs.data) || [];
    const want = authorized() ? /^subscriber/i : /^non.?subscriber/i;
    const tab = tabs.find((t) => want.test((t.attributes || {}).name || '')) || tabs[0];
    const shelves = (tab && tab.relationships && tab.relationships.children && tab.relationships.children.data) || [];
    const title = params.title || (g.attributes && g.attributes.name) || '';
    ctx.title(title);
    ctx.clear();
    page.append(head(params.eyebrow || 'Apple Music', title));
    for (const s of shelves) {
      const el = editorialShelf(s);
      if (el) page.append(el);
    }
  }

  // --- Charts -------------------------------------------------------------------------

  async function viewCharts(page, params, ctx) {
    ctx.title('Charts');
    const q = { types: 'songs,albums,playlists,music-videos', limit: 50 };
    if (params.genre) q.genre = params.genre;
    const [charts, genres] = await Promise.all([
      cached(`charts:${params.genre || ''}`, 600000, () => call(`/v1/catalog/${sf()}/charts`, q)),
      cached('genres', 3600000, () => call(`/v1/catalog/${sf()}/genres`).catch(() => ({ data: [] }))),
    ]);
    if (!ctx.alive()) return;
    ctx.clear();
    const gs = norms0(genres.data);
    const current = gs.find((g) => g.id === params.genre);
    page.append(head('Apple Music', current ? `${current.name} charts` : 'Charts'));
    if (gs.length) {
      const chips = h('div.recent');
      chips.append(h('button', { text: 'All genres', 'aria-pressed': String(!params.genre), onclick: () => go('charts', {}, { replace: true }) }));
      for (const g of gs) if (g.id !== '34') chips.append(h('button', { text: g.name, 'aria-pressed': String(g.id === params.genre), onclick: () => go('charts', { genre: g.id }, { replace: true }) }));
      page.append(chips);
    }
    const res = charts.results || {};
    const first = (k) => (res[k] && res[k][0]) || null;
    const songs = first('songs');
    if (songs) {
      const items = norms(songs.data);
      page.append(shelf(songs.name || 'Top songs', trackList(items.slice(0, 20), { art: true, album: true })));
    }
    for (const k of ['albums', 'playlists', 'music-videos']) {
      const c = first(k);
      if (c && c.data && c.data.length) page.append(shelf(c.name, rail(norms(c.data))));
    }
  }
  const norms0 = (list) => (list || []).map((g) => ({ id: String(g.id), name: String((g.attributes || {}).name || '') })).filter((g) => g.name);

  // --- Search -------------------------------------------------------------------------

  const RECENT_KEY = 'rmhusic.recentSearches';
  const recentSearches = () => {
    try {
      const v = JSON.parse(localStorage.getItem(RECENT_KEY) || '[]');
      return Array.isArray(v) ? v.filter((s) => typeof s === 'string').slice(0, 12) : [];
    } catch (_) {
      return [];
    }
  };
  const rememberSearch = (term) => {
    try {
      const list = [term].concat(recentSearches().filter((t) => t.toLowerCase() !== term.toLowerCase())).slice(0, 12);
      localStorage.setItem(RECENT_KEY, JSON.stringify(list));
    } catch (_) {}
  };

  async function viewSearch(page, params, ctx) {
    ctx.title('Search');
    ctx.clear();
    const input = h('input', { type: 'search', placeholder: 'Artists, songs, albums, playlists, lyrics', 'aria-label': 'Search Apple Music', value: params.term || '' });
    const scope = { value: params.scope || 'catalog' };
    const seg = h('div.seg', { role: 'group', 'aria-label': 'Search in' });
    const results = h('div', { style: 'display:flex;flex-direction:column;gap:40px' });
    const segBtn = (value, label) => {
      const b = h('button', { text: label, 'aria-pressed': String(scope.value === value) });
      b.addEventListener('click', () => {
        scope.value = value;
        setParams({ scope: value });
        Array.from(seg.children).forEach((x) => x.setAttribute('aria-pressed', String(x === b)));
        run();
      });
      return b;
    };
    seg.append(segBtn('catalog', 'Apple Music'), segBtn('library', 'Your library'));
    page.append(h('div.head', null, h('div.hgroup', null, h('h1.h1', { text: 'Search' })), authorized() ? seg : null));
    page.append(h('label.searchbar', { html: ICON.search }, input), results);
    let seq = 0;
    const run = async () => {
      const term = input.value.trim();
      setParams({ term });
      const mine = ++seq;
      if (!term) {
        results.textContent = '';
        const recent = recentSearches();
        if (recent.length) results.append(shelf('Recent searches', h('div.recent', null, recent.map((t) => h('button', { text: t, onclick: () => { input.value = t; run(); } })))));
        results.append(shelf('Browse', h('div.recent', null,
          h('button', { text: 'New', onclick: () => go('new') }),
          h('button', { text: 'Charts', onclick: () => go('charts') }),
          h('button', { text: 'Radio', onclick: () => go('radio') }),
          h('button', { text: 'Spatial Audio', onclick: () => go('grouping', { id: '188736' }) }))));
        return;
      }
      results.textContent = '';
      results.append(h('div.more-loading', { text: 'Searching…' }));
      try {
        const lib = scope.value === 'library' && authorized();
        const r = lib
          ? await call('/v1/me/library/search', { term, types: 'library-songs,library-albums,library-artists,library-playlists,library-music-videos', limit: 25 })
          : await call(`/v1/catalog/${sf()}/search`, { term, types: 'songs,albums,artists,playlists,stations,music-videos,apple-curators,curators', limit: 15, with: 'topResults' });
        if (mine !== seq || !ctx.alive()) return;
        results.textContent = '';
        const res = r.results || {};
        const get = (k) => norms(res[k] && res[k].data);
        const top = get('top').concat(get('topResults'));
        if (top.length) results.append(shelf('Top results', rail(top.slice(0, 10))));
        const songs = lib ? get('library-songs') : get('songs');
        if (songs.length) results.append(shelf('Songs', trackList(songs.slice(0, 12), { art: true, album: true })));
        const order = lib
          ? [['library-artists', 'Artists'], ['library-albums', 'Albums'], ['library-playlists', 'Playlists'], ['library-music-videos', 'Music videos']]
          : [['artists', 'Artists'], ['albums', 'Albums'], ['playlists', 'Playlists'], ['stations', 'Stations'], ['music-videos', 'Music videos'], ['apple-curators', 'Curators'], ['curators', 'Curators']];
        for (const [k, label] of order) {
          const items = get(k);
          if (items.length) results.append(shelf(label, rail(items)));
        }
        if (!results.children.length) results.append(emptyState('No results', `Nothing found for “${term}”${lib ? ' in your library' : ''}.`));
      } catch (e) {
        if (mine !== seq) return;
        results.textContent = '';
        results.append(errorState(e, run));
      }
    };
    const later = debounce(run, 320);
    input.addEventListener('input', later);
    input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') {
        const t = input.value.trim();
        if (t) rememberSearch(t);
        run();
      }
    });
    input.addEventListener('blur', () => {
      const t = input.value.trim();
      if (t) rememberSearch(t);
    });
    run();
    requestAnimationFrame(() => input.focus());
  }

  // --- Library ----------------------------------------------------------------------------

  const LIB_TABS = [
    ['recent', 'Recently added'], ['albums', 'Albums'], ['artists', 'Artists'], ['songs', 'Songs'], ['playlists', 'Playlists'], ['videos', 'Music videos'],
  ];

  async function viewLibrary(page, params, ctx) {
    const tab = LIB_TABS.find((t) => t[0] === params.tab) ? params.tab : 'recent';
    const label = LIB_TABS.find((t) => t[0] === tab)[1];
    ctx.title(label);
    if (!authorized()) {
      ctx.clear();
      page.append(head('Library', label), signInState());
      return;
    }
    const tools = h('div.row-actions');
    const body = h('div');
    const status = h('span.sub');
    ctx.clear();
    page.append(head('Library', label, tools), body);

    const filterBox = (onChange) => {
      const i = h('input', { type: 'search', placeholder: 'Filter', 'aria-label': 'Filter' });
      i.addEventListener('input', debounce(() => onChange(i.value.trim().toLowerCase()), 150));
      i.addEventListener('keydown', (e) => e.stopPropagation());
      return h('label.filter', { html: ICON.search }, i);
    };
    const sortBox = (options, value, onChange) => {
      const s = h('select.sort', { 'aria-label': 'Sort by' }, options.map(([v, l]) => h('option', { value: v, text: l })));
      s.value = value;
      s.addEventListener('change', () => onChange(s.value));
      return s;
    };
    const cmp = (a, b) => a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true });

    if (tab === 'recent') {
      const r = await cached('lib:recent', 60000, () => call('/v1/me/library/recently-added', { limit: 25 }));
      if (!ctx.alive()) return;
      const items = norms(r.data);
      if (!items.length) return body.append(emptyState('Nothing added yet', 'Albums and playlists you add show up here.'));
      body.append(pagedGrid(h('div.grid'), { items, next: r.next }, async (next) => {
        const p = await call(next);
        return { items: norms(p.data), next: p.next };
      }));
      return;
    }

    // Everything else loads the whole list (in pages), then filters and
    // sorts locally.
    const spec = {
      albums: { path: '/v1/me/library/albums', params: { limit: 100 }, sorts: [['added', 'Recently added'], ['title', 'Title'], ['artist', 'Artist'], ['year', 'Release date']], sort: 'added' },
      artists: { path: '/v1/me/library/artists', params: { limit: 100, include: 'catalog' }, sorts: [['title', 'Name']], sort: 'title' },
      songs: { path: '/v1/me/library/songs', params: { limit: 100 }, sorts: [['default', 'Library order'], ['title', 'Title'], ['artist', 'Artist'], ['album', 'Album']], sort: 'default' },
      playlists: { path: '/v1/me/library/playlists', params: { limit: 100 }, sorts: [['default', 'Library order'], ['title', 'Title']], sort: 'default' },
      videos: { path: '/v1/me/library/music-videos', params: { limit: 100 }, sorts: [['default', 'Library order'], ['title', 'Title'], ['artist', 'Artist']], sort: 'default' },
    }[tab];
    let all = [];
    let filter = '';
    let sort = params.sort || spec.sort;
    const draw = () => {
      let list = all;
      if (filter) list = list.filter((i) => (i.title + ' ' + i.artist + ' ' + i.album + ' ' + i.subtitle).toLowerCase().includes(filter));
      if (sort !== 'default') {
        list = list.slice();
        if (sort === 'added') list.sort((a, b) => String((b.raw.attributes || {}).dateAdded || '').localeCompare(String((a.raw.attributes || {}).dateAdded || '')));
        else if (sort === 'title') list.sort((a, b) => cmp(a.title, b.title));
        else if (sort === 'artist') list.sort((a, b) => cmp(a.artist, b.artist) || cmp(a.album, b.album) || (a.disc - b.disc) || (a.track - b.track));
        else if (sort === 'album') list.sort((a, b) => cmp(a.album, b.album) || (a.disc - b.disc) || (a.track - b.track));
        else if (sort === 'year') list.sort((a, b) => String(b.date).localeCompare(String(a.date)));
      }
      body.textContent = '';
      if (!list.length) {
        body.append(filter ? emptyState('No matches', `Nothing in your ${label.toLowerCase()} matches “${filter}”.`) : emptyState(`No ${label.toLowerCase()} yet`, 'Add music from Apple Music and it shows up here.'));
        return;
      }
      if (tab === 'songs') body.append(trackList(list, { art: true, album: true, onPlay: (i) => playSongs(list, i) }));
      else {
        const g = h(tab === 'videos' ? 'div.grid.wide' : 'div.grid');
        chunked(g, list, (i) => card(i), 120);
        body.append(g);
      }
    };
    if (tab === 'songs') {
      tools.append(
        h('button.btn.primary', { html: ICON.play, onclick: () => playSongs(all, 0) }, 'Play'),
        h('button.btn', { html: ICON.shuffle, onclick: () => playSongs(all, 0, { shuffle: true }) }, 'Shuffle'),
      );
    }
    if (tab === 'playlists') tools.append(h('button.btn', { html: ICON.plus, onclick: () => newPlaylistDialog([]) }, 'New playlist'));
    tools.append(filterBox((f) => { filter = f; draw(); }));
    if (spec.sorts.length > 1) tools.append(sortBox(spec.sorts, sort, (v) => { sort = v; setParams({ sort: v }); draw(); }));
    tools.append(status);
    let shown = 0;
    const key = `lib:${tab}`;
    const hit = cache.get(key);
    if (hit && Date.now() - hit.at < 120000) {
      all = hit.value;
      status.textContent = plural(all.length, tab === 'videos' ? 'video' : tab.replace(/s$/, ''));
      draw();
      return;
    }
    body.append(loadingBlock());
    await allPages(spec.path, spec.params, {
      max: 20000,
      onPage: (list, r) => {
        if (!ctx.alive()) throw new Error('left');
        all = norms(list);
        const total = r.meta && r.meta.total;
        status.textContent = total && all.length < total ? `Loading ${all.length.toLocaleString()} of ${total.toLocaleString()}…` : '';
        // Draw the first page right away, then again when everything is in.
        if (shown === 0 || !r.next) {
          shown = all.length;
          draw();
        }
      },
    }).catch((e) => {
      if (e && e.message === 'left') return;
      throw e;
    });
    if (!ctx.alive()) return;
    cache.set(key, { at: Date.now(), value: all });
    status.textContent = plural(all.length, tab === 'videos' ? 'video' : tab.replace(/s$/, ''));
  }

  // --- Albums ---------------------------------------------------------------------------

  const AUDIO = { lossless: 'Lossless', 'hi-res-lossless': 'Hi-Res Lossless', atmos: 'Dolby Atmos', spatial: 'Spatial Audio' };

  async function viewAlbum(page, params, ctx) {
    const lib = !!params.library;
    const path = lib ? `/v1/me/library/albums/${encodeURIComponent(params.id)}` : `/v1/catalog/${sf()}/albums/${encodeURIComponent(params.id)}`;
    const q = lib ? { include: 'tracks,artists,catalog' } : { include: 'tracks,artists', views: 'more-by-artist,other-versions,you-might-also-like,appears-on,related-videos' };
    const r = await cached(`${lib ? 'lib:' : ''}al:${params.id}`, 300000, () => call(path, q));
    if (!ctx.alive()) return;
    const a = (r.data || [])[0];
    if (!a) throw new ApiError(404, 'That album isn’t available.');
    const item = norm(a);
    const at = a.attributes || {};
    const rel = a.relationships || {};
    let tracks = norms(rel.tracks && rel.tracks.data);
    if (rel.tracks && rel.tracks.next) tracks = tracks.concat(norms(await allPages(rel.tracks.next, {}, { max: 600 })));
    if (!ctx.alive()) return;
    ctx.title(item.title);
    ctx.clear();
    const artist = rel.artists && norm((rel.artists.data || [])[0]);
    const kind = at.isSingle ? 'Single' : / - EP$/.test(at.name || '') ? 'EP' : at.isCompilation ? 'Compilation' : 'Album';
    const facts = h('div.facts');
    const genre = (at.genreNames || []).find((g) => g !== 'Music');
    [genre, year(at.releaseDate)].filter(Boolean).forEach((t, i) => facts.append(i ? '·' : '', h('span', { text: t })));
    for (const t of at.audioTraits || []) if (AUDIO[t] && !(t === 'lossless' && (at.audioTraits || []).includes('hi-res-lossless'))) facts.append(h('span.tag', { text: AUDIO[t] }));
    const notes = at.editorialNotes ? plainText(at.editorialNotes.standard || at.editorialNotes.short) : '';
    page.append(h('div.hero', null, artEl(item, 300, { eager: true }),
      h('div.info', null,
        h('span.eyebrow', { text: kind + (lib ? ' · In your library' : '') }),
        h('h1.h1', null, item.title, explicitBadge(item)),
        artist ? h('button.by.link', { text: artist.title || item.artist, onclick: () => openItem(artist) }) : h('div.by', { text: item.artist }),
        facts, notesBlock(notes), collectionActions(item))));
    if (lib && item.catalogId) page.append(h('div', null, h('button.btn', { html: ICON.album, onclick: () => go('album', { id: item.catalogId }) }, 'Show the whole album')));
    page.append(trackList(tracks, { numbers: true, discs: true, artist: !!at.isCompilation, ctx: { inAlbum: true }, onPlay: (i) => playItem(item, { startWith: i }) }));
    const total = tracks.reduce((s, t) => s + t.duration, 0);
    const foot = h('div.foot-facts');
    if (at.releaseDate) foot.append(h('span', { text: longDate(at.releaseDate) }));
    foot.append(h('span', { text: `${plural(tracks.length, 'song')}, ${fmtLong(total)}` }));
    if (at.copyright) foot.append(h('span', { text: at.copyright }));
    if (at.recordLabel) foot.append(h('span', { text: at.recordLabel }));
    page.append(foot);
    viewShelves(page, a.views, ['more-by-artist', 'other-versions', 'you-might-also-like', 'appears-on', 'related-videos'], { inArtist: false });
  }

  // `views` on a resource (album, artist, playlist), as shelves.
  function viewShelves(page, views, order, ctx) {
    if (!views) return;
    for (const name of order) {
      const v = views[name];
      if (!v || !v.data || !v.data.length) continue;
      const title = (v.attributes && v.attributes.title) || '';
      const items = norms(v.data);
      const seeAll = v.next || v.href ? () => go('list', { href: v.href || v.next, title }) : null;
      const s = itemsShelf(title, items, seeAll, ctx);
      if (s) page.append(s);
    }
  }

  // --- Playlists --------------------------------------------------------------------------

  async function viewPlaylist(page, params, ctx) {
    const lib = !!params.library;
    const path = lib ? `/v1/me/library/playlists/${encodeURIComponent(params.id)}` : `/v1/catalog/${sf()}/playlists/${encodeURIComponent(params.id)}`;
    const q = lib ? { include: 'catalog' } : { include: 'tracks,curator', views: 'featured-artists,more-by-curator' };
    const r = await cached(`${lib ? 'lib:' : ''}pl:${params.id}`, 120000, () => call(path, q));
    if (!ctx.alive()) return;
    const p = (r.data || [])[0];
    if (!p) throw new ApiError(404, 'That playlist isn’t available.');
    const item = norm(p);
    const at = p.attributes || {};
    const rel = p.relationships || {};
    let tracks;
    if (lib) tracks = norms(await cached(`lib:pl:${params.id}:tracks`, 120000, () => allPages(`${path}/tracks`, { limit: 100 }, { max: 5000 }).catch((e) => (e.status === 404 ? [] : Promise.reject(e)))));
    else {
      tracks = norms(rel.tracks && rel.tracks.data);
      if (rel.tracks && rel.tracks.next) tracks = tracks.concat(norms(await allPages(rel.tracks.next, {}, { max: 5000 })));
    }
    if (!ctx.alive()) return;
    ctx.title(item.title);
    ctx.clear();
    const curator = rel.curator && norm((rel.curator.data || [])[0]);
    const total = tracks.reduce((s, t) => s + t.duration, 0);
    const facts = h('div.facts');
    const bits = [];
    if (at.lastModifiedDate) bits.push('Updated ' + longDate(String(at.lastModifiedDate).slice(0, 10)));
    if (tracks.length) bits.push(`${plural(tracks.length, 'song')}, ${fmtLong(total)}`);
    bits.forEach((t, i) => facts.append(i ? '·' : '', h('span', { text: t })));
    const desc = at.description ? plainText(at.description.standard || at.description.short) : at.editorialNotes ? plainText(at.editorialNotes.standard || at.editorialNotes.short) : '';
    page.append(h('div.hero', null, artEl(item.artwork ? item : Object.assign({}, item, { artwork: tracks[0] && tracks[0].artwork }), 300, { eager: true }),
      h('div.info', null,
        h('span.eyebrow', { text: lib ? 'Playlist · In your library' : 'Playlist' }),
        h('h1.h1', { text: item.title }),
        curator ? h('button.by.link', { text: curator.title, onclick: () => openItem(curator) }) : at.curatorName ? h('div.by', { text: at.curatorName }) : null,
        facts, notesBlock(desc), collectionActions(item, { playlist: item }))));
    if (!tracks.length) page.append(emptyState('No songs yet', lib ? 'Use “Add to playlist…” on any song or album to add it here.' : 'This playlist is empty.'));
    else page.append(trackList(tracks, { art: true, album: true, ctx: { playlist: item }, onPlay: (i) => playItem(item, { startWith: i }) }));
    viewShelves(page, p.views, ['featured-artists', 'more-by-curator']);
  }

  // --- Artists -------------------------------------------------------------------------------

  const ARTIST_VIEWS = ['top-songs', 'latest-release', 'full-albums', 'singles', 'live-albums', 'compilation-albums', 'appears-on-albums', 'playlists', 'featured-playlists', 'top-music-videos', 'similar-artists'];

  async function viewArtist(page, params, ctx) {
    let id = params.id;
    let libraryAlbums = [];
    let libName = '';
    if (params.library) {
      const r = await cached(`lib:ar:${id}`, 120000, () => call(`/v1/me/library/artists/${encodeURIComponent(id)}`, { include: 'catalog' }));
      const a = (r.data || [])[0];
      if (!a) throw new ApiError(404, 'That artist isn’t in your library.');
      libName = (a.attributes || {}).name || '';
      libraryAlbums = norms(await cached(`lib:ar:${id}:albums`, 120000, () => allPages(`/v1/me/library/artists/${encodeURIComponent(id)}/albums`, { limit: 100 }, { max: 1000 })));
      const cat = catalogOf(a);
      id = cat ? cat.id : '';
    }
    let a = null;
    if (id) {
      const r = await cached(`ar:${id}`, 300000, () => call(`/v1/catalog/${sf()}/artists/${encodeURIComponent(id)}`, { views: ARTIST_VIEWS.join(','), extend: 'artistBio,bornOrFormed,editorialArtwork,origin,plainEditorialNotes', 'limit[top-songs]': 20 }));
      a = (r.data || [])[0] || null;
    }
    if (!ctx.alive()) return;
    if (!a && !libName) throw new ApiError(404, 'That artist isn’t available.');
    const item = a ? norm(a) : { id: params.id, kind: 'artist', library: true, title: libName, subtitle: '', artwork: libraryAlbums[0] && libraryAlbums[0].artwork, catalogId: '' };
    const at = (a && a.attributes) || {};
    ctx.title(item.title);
    ctx.clear();
    const ea = at.editorialArtwork || {};
    const bannerArt = ea.bannerUber || ea.subscriptionHero || ea.centeredFullscreenBackground;
    const actions = h('div.row-actions', null,
      a ? h('button.btn.primary', { html: ICON.play, onclick: () => playItem(item) }, 'Play') : null,
      a ? h('button.btn', { html: ICON.shuffle, onclick: () => playItem(item, { shuffle: true }) }, 'Shuffle') : null,
      a ? h('button.btn', { html: ICON.radio, onclick: () => startStation(item) }, 'Station') : null);
    if (a) actions.append(moreButton(item));
    if (actions.lastChild) {
      actions.lastChild.classList.add('btn', 'icon');
      actions.lastChild.style.opacity = '1';
    }
    if (bannerArt) {
      const b = h('div.banner');
      const u = artUrl(bannerArt, 1600, 'wide');
      if (u) b.append(h('img', { alt: '', src: u }));
      b.append(h('div.over', null, h('h1.h1', { text: item.title }), actions));
      page.classList.add('flush');
      $('.top').classList.add('float');
      page.append(b);
    } else {
      page.append(h('div.hero.artist', null, artEl(item, 300, { round: true, eager: true }),
        h('div.info', null, h('span.eyebrow', { text: 'Artist' }), h('h1.h1', { text: item.title }), (at.genreNames || [])[0] ? h('div.facts', { text: at.genreNames[0] }) : null, actions)));
    }
    if (libraryAlbums.length) page.append(shelf('In your library', rail(libraryAlbums, { inArtist: true })));
    if (a) {
      const v = a.views || {};
      const latest = v['latest-release'] && norms(v['latest-release'].data)[0];
      const top = v['top-songs'] && norms(v['top-songs'].data);
      if (top && top.length) page.append(shelf((v['top-songs'].attributes || {}).title || 'Top songs', songRail(top), () => go('list', { href: `/v1/catalog/${sf()}/artists/${id}/view/top-songs`, title: `${item.title}: Top songs` })));
      if (latest) page.append(shelf('Latest release', h('div', { style: 'max-width:200px' }, card(latest, { inArtist: true }))));
      viewShelves(page, v, ARTIST_VIEWS.filter((n) => n !== 'top-songs' && n !== 'latest-release'), { inArtist: true });
      const bio = plainText(at.artistBio || (at.plainEditorialNotes && (at.plainEditorialNotes.standard || at.plainEditorialNotes.short)) || '');
      if (bio || at.origin || at.bornOrFormed) {
        const dl = h('dl');
        if (at.origin) dl.append(h('div', null, h('dt', { text: 'From' }), h('dd', { text: at.origin })));
        if (at.bornOrFormed) dl.append(h('div', null, h('dt', { text: /group|band/i.test(bio) ? 'Formed' : 'Born' }), h('dd', { text: longDate(at.bornOrFormed) })));
        if ((at.genreNames || [])[0]) dl.append(h('div', null, h('dt', { text: 'Genre' }), h('dd', { text: at.genreNames[0] })));
        page.append(shelf('About ' + item.title, h('div.about', null, bio ? notesBlock(bio) : h('div'), dl)));
      }
    }
  }

  // --- Curators and "See all" -----------------------------------------------------------

  async function viewCurator(page, params, ctx) {
    const type = /^(apple-curators|curators|record-labels)$/.test(params.type) ? params.type : 'curators';
    const r = await cached(`cu:${type}:${params.id}`, 300000, () => call(`/v1/catalog/${sf()}/${type}/${encodeURIComponent(params.id)}`, { include: 'playlists' }));
    if (!ctx.alive()) return;
    const c = (r.data || [])[0];
    if (!c) throw new ApiError(404, 'That page isn’t available.');
    const item = norm(c);
    ctx.title(item.title);
    ctx.clear();
    const at = c.attributes || {};
    const notes = at.editorialNotes ? plainText(at.editorialNotes.standard || at.editorialNotes.short) : '';
    page.append(h('div.hero', null, artEl(item, 300, { eager: true }), h('div.info', null, h('span.eyebrow', { text: item.subtitle }), h('h1.h1', { text: item.title }), notesBlock(notes))));
    const pl = c.relationships && c.relationships.playlists;
    if (pl && pl.data && pl.data.length) {
      page.append(shelf('Playlists', pagedGrid(h('div.grid'), { items: norms(pl.data), next: pl.next }, async (next) => {
        const p = await call(next);
        return { items: norms(p.data), next: p.next };
      })));
    }
  }

  async function viewList(page, params, ctx) {
    if (typeof params.href !== 'string' || !params.href.startsWith('/v1/')) throw new ApiError(400, 'That list isn’t available.');
    const r = await cached('list:' + params.href, 300000, () => call(params.href, { limit: 100 }));
    if (!ctx.alive()) return;
    let data = r.data || [];
    let next = r.next;
    // Rooms wrap their contents in a relationship.
    if (data.length === 1 && data[0].relationships && data[0].relationships.contents) {
      next = data[0].relationships.contents.next;
      data = data[0].relationships.contents.data || [];
    }
    const items = norms(data);
    ctx.title(params.title || 'See all');
    ctx.clear();
    page.append(head('', params.title || 'See all'));
    const fetchPage = async (n) => {
      const p = await call(n);
      return { items: norms(p.data), next: p.next };
    };
    if (items.length && items.filter((i) => i.kind === 'song').length > items.length / 2) {
      const all = items.slice();
      const box = h('div.tracks.with-art.with-album');
      page.append(pagedGrid(box, { items, next }, async (n) => {
        const p = await fetchPage(n);
        all.push(...p.items);
        return p;
      }, null, (s) => songRow(s, all.indexOf(s), all, { art: true, album: true })));
    } else {
      page.append(pagedGrid(h(items.some((i) => i.kind === 'video') ? 'div.grid.wide' : 'div.grid'), { items, next }, fetchPage));
    }
  }
