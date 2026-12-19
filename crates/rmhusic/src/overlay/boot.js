// The window's frame, the router that fills it, and start-up.

  const SKELETON = `
<div class="app" part="app">
  <aside class="side" aria-label="rMhusic">
    <div class="brand"><span class="dot" aria-hidden="true"></span>rMhusic</div>
    <button class="find" data-route="search">${ICON.search}<span>Search</span><kbd data-mod></kbd></button>
    <nav class="group" aria-label="Listen"><span class="label">Listen</span>
      <button class="nav" data-route="home">${ICON.home}<span>Home</span></button>
      <button class="nav" data-route="new">${ICON.grid}<span>New</span></button>
      <button class="nav" data-route="radio">${ICON.radio}<span>Radio</span></button>
      <button class="nav" data-route="charts">${ICON.list}<span>Charts</span></button>
    </nav>
    <nav class="group" aria-label="Library"><span class="label">Library</span>
      <button class="nav" data-route="lib" data-tab="recent">${ICON.clock}<span>Recently added</span></button>
      <button class="nav" data-route="lib" data-tab="albums">${ICON.album}<span>Albums</span></button>
      <button class="nav" data-route="lib" data-tab="artists">${ICON.artist}<span>Artists</span></button>
      <button class="nav" data-route="lib" data-tab="songs">${ICON.note}<span>Songs</span></button>
      <button class="nav" data-route="lib" data-tab="videos">${ICON.video}<span>Music videos</span></button>
    </nav>
    <nav class="group" aria-label="Playlists"><span class="label">Playlists<button data-act="new-playlist" aria-label="New playlist" title="New playlist">${ICON.plus}</button></span>
      <div data-f="playlists" style="display:flex;flex-direction:column;gap:1px"></div>
      <button class="nav dim" data-route="lib" data-tab="playlists"><span>All playlists</span></button>
    </nav>
    <div class="group tail">
      <button class="nav" data-act="apple">${ICON.apple}<span>Apple view</span></button>
      <button class="nav" data-act="settings">${ICON.gear}<span>Settings</span></button>
    </div>
  </aside>
  <main>
    <div class="top">
      <button class="round-btn" data-act="back" aria-label="Back" disabled>${ICON.back}</button>
      <button class="round-btn" data-act="forward" aria-label="Forward" disabled>${ICON.forward}</button>
      <span class="ttl"></span>
    </div>
    <section class="now" aria-label="Now playing" hidden>
      <div class="art"></div>
      <div class="col">
        <div style="display:flex;flex-direction:column;gap:10px;align-items:flex-start">
          <button class="eyebrow link" data-act="goto-album" data-f="from"></button>
          <h1 class="title" data-f="title"></h1>
          <button class="artist link" data-act="goto-artist" data-f="artist"></button>
        </div>
        <div><div class="bar-track" data-seek role="slider" aria-label="Position"><div class="bar-fill"></div></div>
          <div class="times"><span data-f="pos">0:00</span><span data-f="left"></span></div></div>
        <div class="controls">
          <button class="icon mode" data-mode="shuffle" aria-label="Shuffle">${ICON.shuffle}</button>
          <button class="big icon" data-cmd="previous" aria-label="Previous">${ICON.prev}</button>
          <button class="playbtn" data-cmd="toggle" aria-label="Play">${ICON.play}</button>
          <button class="big icon" data-cmd="next" aria-label="Next">${ICON.next}</button>
          <button class="icon mode" data-mode="repeat" aria-label="Repeat">${ICON.repeat}</button>
        </div>
        <div class="extras">
          <button class="round-btn" data-act="love" aria-label="Love">${ICON.heart}</button>
          <button class="round-btn" data-route="lyrics" aria-label="Lyrics">${ICON.lyrics}</button>
          <button class="round-btn" data-route="queue" aria-label="Up next">${ICON.list}</button>
          <button class="round-btn" data-act="now-more" aria-label="More">${ICON.more}</button>
        </div>
        <div class="video-note" hidden>${ICON.video}<span style="flex:1">This is a music video. It plays in Apple view.</span><button class="btn" data-act="apple">Watch</button></div>
        <button class="upnext" data-route="queue" hidden>
          <span class="art"></span>
          <span style="display:flex;flex-direction:column;gap:2px;min-width:0">
            <span class="eyebrow" style="font-size:11px">Up next</span>
            <span data-f="next"></span>
          </span>
        </button>
      </div>
    </section>
    <section class="now-empty page" hidden></section>
    <div class="dyn"></div>
  </main>
  <footer class="player" aria-label="Player" hidden>
    <button class="who" data-route="now"><span class="art"></span><span class="meta"><span class="t" data-f="title"></span><span class="a" data-f="artist"></span></span></button>
    <div class="mid">
      <div class="controls">
        <button class="icon mode" data-mode="shuffle" aria-label="Shuffle">${ICON.shuffle}</button>
        <button class="icon" data-cmd="previous" aria-label="Previous">${ICON.prev}</button>
        <button class="playbtn" data-cmd="toggle" aria-label="Play">${ICON.play}</button>
        <button class="icon" data-cmd="next" aria-label="Next">${ICON.next}</button>
        <button class="icon mode" data-mode="repeat" aria-label="Repeat">${ICON.repeat}</button>
      </div>
      <div class="line"><span data-f="pos">0:00</span><div class="bar-track" data-seek role="slider" aria-label="Position"><div class="bar-fill"></div></div><span data-f="dur">0:00</span></div>
    </div>
    <div class="right">
      <button data-route="lyrics" aria-label="Lyrics" title="Lyrics">${ICON.lyrics}</button>
      <button data-route="queue" aria-label="Up next" title="Up next">${ICON.list}</button>
      <div class="vol"><button data-act="mute" aria-label="Mute">${ICON.volume}</button><div class="bar-track" role="slider" aria-label="Volume"><div class="bar-fill"></div></div></div>
      <button data-act="mini" aria-label="Mini player" title="Mini player">${ICON.mini}</button>
    </div>
  </footer>
</div>
<button class="return" hidden><span class="dot" aria-hidden="true"></span>rMhusic view</button>
`;

  const VIEWS = {
    home: viewHome,
    new: (page, p, ctx) => viewEditorial(page, { name: 'music', title: 'New' }, ctx),
    radio: (page, p, ctx) => viewEditorial(page, { name: 'radio', title: 'Radio' }, ctx),
    grouping: viewEditorial,
    charts: viewCharts,
    search: viewSearch,
    lib: viewLibrary,
    album: viewAlbum,
    playlist: viewPlaylist,
    artist: viewArtist,
    curator: viewCurator,
    list: viewList,
    queue: viewQueue,
    lyrics: viewLyrics,
  };

  function paintNav(route) {
    $$('[data-route]').forEach((b) => {
      if (!b.classList.contains('nav')) {
        if (b.closest('.right')) b.toggleAttribute('aria-current', b.dataset.route === route.name);
        return;
      }
      const on = b.dataset.route === route.name &&
        (!b.dataset.tab || b.dataset.tab === (route.params.tab || 'recent')) &&
        (!b.dataset.id || b.dataset.id === route.params.id);
      if (on) b.setAttribute('aria-current', 'page');
      else b.removeAttribute('aria-current');
    });
    $('[data-act="back"]').disabled = nav.at <= 0;
    $('[data-act="forward"]').disabled = nav.at >= nav.stack.length - 1;
  }

  async function showRoute(route) {
    if (!ui.root) return;
    const token = ++nav.token;
    clearTimeout(lyricLoop);
    paintNav(route);
    const main = $('main');
    const top = $('.top');
    $('.top .ttl').textContent = '';
    const isNow = route.name === 'now';
    const has = !!ui.track;
    $('.now').hidden = !isNow || !has;
    const empty = $('.now-empty');
    empty.hidden = !isNow || has;
    if (isNow && !has && !empty.children.length) {
      empty.append(emptyState('Nothing playing', 'Find something in Home, New, Radio or your library, or search for it.', [
        h('button.btn.primary', { html: ICON.search, onclick: () => go('search') }, 'Search'),
        h('button.btn', { text: 'Your library', onclick: () => go('lib', { tab: 'recent' }) }),
      ]));
    }
    $('.player').hidden = !has || isNow;
    top.classList.toggle('clear', isNow || route.name === 'lyrics' || route.name === 'artist');
    top.classList.remove('float');
    top.classList.remove('scrolled');
    const dyn = $('.dyn');
    if (isNow) {
      dyn.textContent = '';
      main.scrollTop = 0;
      paintModes();
      return;
    }
    const page = h('section.page');
    dyn.replaceChildren(page);
    const ctx = {
      route,
      alive: () => token === nav.token,
      title: (t) => {
        if (token === nav.token) $('.top .ttl').textContent = t || '';
      },
      clear: () => {
        if (token === nav.token) page.textContent = '';
      },
    };
    page.append(loadingBlock());
    main.scrollTop = 0;
    try {
      await ready().catch(() => {});
      if (!ctx.alive()) return;
      await (VIEWS[route.name] || viewHome)(page, route.params || {}, ctx);
    } catch (e) {
      if (ctx.alive()) {
        page.className = 'page';
        page.replaceChildren(errorState(e, () => showRoute(route)));
      }
    }
    if (ctx.alive() && route.scroll) requestAnimationFrame(() => (main.scrollTop = route.scroll));
    paintModes();
    paintPlaying();
  }

  function refreshRoute() {
    const r = current();
    r.scroll = $('main').scrollTop;
    showRoute(r);
  }

  // Whether the screens on show were drawn signed in. Apple's page doesn't
  // always say when that changes (it can restore a saved sign-in after it
  // has loaded, or pick one up from its sign-in window without an event),
  // so the overlay also checks every few seconds; see the end of this file.
  let shownAuth = null;
  function authChanged() {
    shownAuth = authorized();
    forget('');
    refreshSidebar();
    refreshRoute();
  }

  // Apple's page opens some dialogs of its own with showModal(): a welcome
  // screen after a first sign-in, terms to accept. While one is open the
  // browser ignores clicks everywhere else, the overlay included, and the
  // overlay hides the dialog. So show Apple's page until it's answered, then
  // come back.
  let awayForApple = false;
  function appleDialogOpen() {
    try {
      return !!document.querySelector('dialog:modal');
    } catch (_) {
      return !!document.querySelector('dialog[open]');
    }
  }
  function watchAppleDialogs() {
    const open = appleDialogOpen();
    if (open && ui.showing) {
      awayForApple = true;
      setShowing(false);
      toast('Apple Music is asking you something. rMhusic comes back once you’ve answered.', 6000);
    } else if (!open && awayForApple) {
      awayForApple = false;
      if (!ui.showing) setShowing(true);
    }
  }

  async function refreshSidebar() {
    if (!ui.root) return;
    const box = $('[data-f="playlists"]');
    try {
      await ready();
    } catch (_) {}
    box.textContent = '';
    shownAuth = authorized();
    if (!shownAuth) {
      box.append(h('button.nav.dim', { html: ICON.signin, onclick: signIn }, h('span', { text: 'Sign in to see your playlists' })));
      return;
    }
    try {
      const lists = await libraryPlaylists();
      box.textContent = '';
      for (const p of lists.slice(0, 40)) {
        box.append(h('button.nav', { 'data-route': 'playlist', 'data-id': p.id, title: p.title, onclick: () => go('playlist', { id: p.id, library: true }) }, h('span', { text: p.title })));
      }
      paintNav(current());
    } catch (_) {}
  }

  function mount() {
    if (ui.host || !document.body) return;
    const host = document.createElement('rmhusic-ui');
    const root = host.attachShadow({ mode: 'closed' });
    const style = document.createElement('style');
    style.textContent = STYLE;
    const tpl = document.createElement('template');
    tpl.innerHTML = SKELETON;
    root.append(style, tpl.content);
    document.documentElement.append(host);
    ui.host = host;
    ui.root = root;
    $$('[data-mod]').forEach((k) => (k.textContent = isMac ? '⌘K' : 'Ctrl K'));

    root.addEventListener('click', (e) => {
      const el = e.target.closest('[data-route],[data-cmd],[data-act],[data-mode]');
      if (!el || !root.contains(el)) return;
      if (el.dataset.route && el.dataset.route !== 'playlist') return go(el.dataset.route, el.dataset.tab ? { tab: el.dataset.tab } : {});
      if (el.dataset.cmd) return cmd(el.dataset.cmd);
      if (el.dataset.mode === 'shuffle') return toggleShuffle();
      if (el.dataset.mode === 'repeat') return cycleRepeat();
      switch (el.dataset.act) {
        case 'apple': return setShowing(false);
        case 'settings': return send({ type: 'open', what: 'settings' });
        case 'mini': return send({ type: 'open', what: 'mini' });
        case 'back': return back();
        case 'forward': return forward();
        case 'mute': return toggleMute();
        case 'new-playlist': return newPlaylistDialog([]);
        case 'love': {
          const it = currentItem();
          if (!it) return;
          if (!authorized()) return toast('Sign in to Apple Music to love songs.');
          const v = nowState.loved === 1 ? 0 : 1;
          nowState.loved = v;
          paintLove();
          return setRating(it, v).catch((err) => toast(`Couldn’t change that: ${err.message}`));
        }
        case 'now-more': {
          const it = currentItem();
          if (!it) return;
          const r = el.getBoundingClientRect();
          return itemMenu(it, el, r.left, r.bottom + 6);
        }
        case 'goto-album':
        case 'goto-artist': {
          const it = currentItem();
          if (!it || it.kind !== 'song') return;
          return related(it, el.dataset.act === 'goto-album' ? 'albums' : 'artists').then((x) => (x ? openItem(x) : toast('Couldn’t find that.')));
        }
      }
    });
    $('.return').addEventListener('click', () => setShowing(true));
    const main = $('main');
    main.addEventListener('scroll', () => $('.top').classList.toggle('scrolled', main.scrollTop > 40), { passive: true });
    setupSliders();
    applyConfig(CONFIG);
    setShowing(ui.enabled);
    new MutationObserver(watchAppleDialogs).observe(document.documentElement, { subtree: true, attributes: true, attributeFilter: ['open'] });
    watchAppleDialogs();
    go(ui.track ? 'now' : 'home');
    refreshSidebar();
    ready().then((p) => {
      try {
        p.addEventListener('authorizationStatusDidChange', authChanged);
        p.addEventListener('queueItemsDidChange', () => renderUpNext());
      } catch (_) {}
    }).catch(() => {});
  }

  // Window shortcuts while the rMhusic view shows.
  window.addEventListener('keydown', (e) => {
    if (!ui.enabled) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    if (mod && !e.shiftKey && !e.altKey && key === 'k') {
      e.preventDefault();
      e.stopPropagation();
      return openPalette();
    }
    if (!ui.showing || !ui.root) return;
    const typing = (() => {
      const a = ui.root.activeElement;
      return a && (a.tagName === 'INPUT' || a.tagName === 'SELECT' || a.tagName === 'TEXTAREA');
    })();
    if (mod && !e.shiftKey && !e.altKey && key === 'f') { e.preventDefault(); e.stopPropagation(); return go('search'); }
    if (mod && !e.shiftKey && (key === '[' || (isMac ? false : e.altKey && e.key === 'ArrowLeft'))) { e.preventDefault(); return back(); }
    if (mod && !e.shiftKey && key === ']') { e.preventDefault(); return forward(); }
    if (!mod && e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); return back(); }
    if (!mod && e.altKey && e.key === 'ArrowRight') { e.preventDefault(); return forward(); }
    if (typing || mod || e.altKey) return;
    const a = ui.root.activeElement;
    if (e.key === ' ' && !(a && (a.tagName === 'BUTTON' || a.getAttribute('role') === 'button' || a.getAttribute('role') === 'link'))) {
      e.preventDefault();
      e.stopPropagation();
      cmd('toggle');
    }
  }, true);

  listeners.push(render);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount);
  else mount();
  // Apple's app may replace parts of the document; stay mounted, and keep
  // its page hidden while ours shows (a dialog that went without closing
  // shows up here). Redraw if the sign-in changed unseen.
  setInterval(() => {
    if (!ui.host) return;
    if (!ui.host.isConnected) document.documentElement.append(ui.host);
    cover();
    watchAppleDialogs();
    if (shownAuth !== null && authorized() !== shownAuth) authChanged();
  }, 2000);
