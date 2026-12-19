// rMhusic's own interface, drawn over Apple's page.
//
// Apple's page keeps running underneath and does the playing; this interface
// reads the page's player and asks it for music (through bridge.js and
// data.js) and presses its controls. The overlay is a set of fragments
// (core, data, play, menu, views, now, boot) that run after bridge.js in the
// same function, so they share `CONFIG`, `player`, `read`, `cmd`, `send`,
// `listeners`, `configure`, `sleepInfo`, `tick` and `STYLE` (the
// stylesheet, overlay/style.css).
//
// "Apple view" hides it and shows Apple's page as is: for signing in and for
// watching music videos. Data from Apple goes in with textContent; innerHTML
// is only ever given the icons below.

  const ICON = {
    play: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>',
    pause: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M7 5h4v14H7zM13 5h4v14h-4z"/></svg>',
    prev: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M18 5v14l-10-7zM6 5h2v14H6z"/></svg>',
    next: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 5v14l10-7zM16 5h2v14h-2z"/></svg>',
    search: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>',
    list: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 6h16M4 12h16M4 18h10"/></svg>',
    mini: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><rect x="12" y="12" width="6" height="5" rx="1"/></svg>',
    gear: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/></svg>',
    moon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>',
    apple: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>',
    back: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m15 18-6-6 6-6"/></svg>',
    forward: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>',
    shuffle: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5"/></svg>',
    repeat: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m17 2 4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3"/></svg>',
    repeat1: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m17 2 4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3"/><path d="M11 10h1v5" stroke-width="1.8"/></svg>',
    heart: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1L12 21l7.8-7.6 1-1a5.5 5.5 0 0 0 0-7.8z"/></svg>',
    heartOn: '<svg viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1L12 21l7.8-7.6 1-1a5.5 5.5 0 0 0 0-7.8z"/></svg>',
    dislike: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 15v4a3 3 0 0 0 3 3l4-9V2H5.7a2 2 0 0 0-2 1.7l-1.4 9a2 2 0 0 0 2 2.3zM17 2h3a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-3"/></svg>',
    plus: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>',
    check: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12 5 5L20 7"/></svg>',
    more: '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/></svg>',
    lyrics: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
    volume: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4zM15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"/></svg>',
    muted: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H2v6h4l5 4zM22 9l-6 6M16 9l6 6"/></svg>',
    radio: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="2"/><path d="M16.2 7.8a6 6 0 0 1 0 8.4M7.8 16.2a6 6 0 0 1 0-8.4M19 5a10 10 0 0 1 0 14M5 19A10 10 0 0 1 5 5"/></svg>',
    home: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1z"/></svg>',
    grid: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>',
    clock: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>',
    album: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/></svg>',
    artist: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/></svg>',
    note: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>',
    playlist: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h12M3 12h12M3 18h8M17 18V8l4-1"/><circle cx="15" cy="18" r="2"/></svg>',
    video: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5" width="15" height="14" rx="2"/><path d="m17 10 5-3v10l-5-3"/></svg>',
    link: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7"/><path d="M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"/></svg>',
    next1: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h11M3 12h7M3 18h7M15 12l6 4-6 4z"/></svg>',
    later: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18M3 12h18M3 18h9M17 15v6M14 18h6"/></svg>',
    trash: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18M8 6V4h8v2M6 6l1 15h10l1-15"/></svg>',
    x: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18M6 6l12 12"/></svg>',
    signin: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4M10 17l5-5-5-5M15 12H3"/></svg>',
  };

  // --- Small helpers ---------------------------------------------------------

  // h('div.a.b', {text, html (icons only), on<event>, style, dataset, attr...}, ...children)
  function h(tag, props, ...kids) {
    const [name, ...classes] = tag.split('.');
    const el = document.createElement(name || 'div');
    if (classes.length) el.className = classes.join(' ');
    if (props) {
      for (const [k, v] of Object.entries(props)) {
        if (v == null || v === false) continue;
        if (k === 'text') el.textContent = String(v);
        else if (k === 'html') el.innerHTML = v;
        else if (k === 'style') el.style.cssText = v;
        else if (k === 'dataset') Object.assign(el.dataset, v);
        else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
        else el.setAttribute(k, v === true ? '' : String(v));
      }
    }
    for (const k of kids.flat(Infinity)) if (k != null && k !== false) el.append(k instanceof Node ? k : String(k));
    return el;
  }

  const ui = {
    host: null,
    root: null,
    enabled: !!(CONFIG && CONFIG.ui),
    showing: !!(CONFIG && CONFIG.ui),
    track: null,
    sleepUntil: 0,
  };

  const $ = (sel) => ui.root.querySelector(sel);
  const $$ = (sel) => Array.from(ui.root.querySelectorAll(sel));
  const setText = (f, text) => $$(`[data-f="${f}"]`).forEach((el) => (el.textContent = text));
  const isMac = /Mac/.test(navigator.platform || '');
  const plural = (n, one, many) => `${n.toLocaleString()} ${n === 1 ? one : many || one + 's'}`;

  const fmt = (s) => {
    s = Math.max(0, Math.floor(s || 0));
    const m = Math.floor(s / 60);
    const r = String(s % 60).padStart(2, '0');
    return m >= 60 ? `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:${r}` : `${m}:${r}`;
  };
  const fmtLong = (s) => {
    const m = Math.round((s || 0) / 60);
    if (m < 60) return plural(m, 'minute');
    const hrs = Math.floor(m / 60);
    const rest = m % 60;
    return `${plural(hrs, 'hour')}${rest ? ', ' + plural(rest, 'minute') : ''}`;
  };
  const year = (d) => (typeof d === 'string' && /^\d{4}/.test(d) ? d.slice(0, 4) : '');
  const longDate = (d) => {
    try {
      return new Date(d + (d.length === 10 ? 'T12:00:00' : '')).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' });
    } catch (_) {
      return d || '';
    }
  };
  // Editorial text arrives as HTML; keep only the words.
  const plainText = (s) => {
    if (typeof s !== 'string' || !s) return '';
    try {
      const doc = new DOMParser().parseFromString(s.replace(/<br\s*\/?>/gi, '\n'), 'text/html');
      return (doc.body.textContent || '').trim();
    } catch (_) {
      return s.replace(/<[^>]*>/g, '');
    }
  };
  const debounce = (f, ms) => {
    let t = 0;
    return (...a) => {
      clearTimeout(t);
      t = setTimeout(() => f(...a), ms);
    };
  };

  // --- Toasts and the top layer (menus, dialogs, the palette) --------------

  let toastTimer = 0;
  // A short message at the bottom. `ms` keeps it up longer, for something
  // still under way; the next toast replaces it.
  function toast(text, ms = 3200) {
    if (!ui.root) return;
    const old = $('.toast');
    if (old) old.remove();
    const t = h('div.toast', { role: 'status', text });
    ui.root.append(t);
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => t.remove(), ms);
  }

  // One thing at a time sits in the layer; Esc or a click outside closes it.
  let layerClose = null;
  function openLayer(node, { onClose, scrim = false } = {}) {
    closeLayer();
    const layer = h('div.layer', { role: 'presentation' });
    const inner = scrim ? h('div.scrim', null, node) : node;
    layer.append(inner);
    layer.addEventListener('mousedown', (e) => {
      if (e.target === layer || e.target === inner && scrim) closeLayer();
    });
    layer.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      if (e.target === layer) closeLayer();
    });
    ui.root.append(layer);
    layerClose = () => {
      layer.remove();
      layerClose = null;
      if (onClose) onClose();
    };
    return layer;
  }
  function closeLayer() {
    if (layerClose) layerClose();
  }

  // --- Showing and hiding ----------------------------------------------------

  // While the rMhusic view covers the window, Apple's page isn't drawn at
  // all: its <body> skips layout and painting (our interface is mounted on
  // <html>, outside it). Its scripts, and so the player, keep running.
  const COVER = 'data-rmhusic-cover';
  let coverStyle = null;
  function cover() {
    const html = document.documentElement;
    if (!coverStyle) {
      coverStyle = document.createElement('style');
      coverStyle.textContent =
        `@supports (content-visibility: hidden) { html[${COVER}] > body { content-visibility: hidden !important; } }` +
        `@supports not (content-visibility: hidden) { html[${COVER}] > body { display: none !important; } }`;
    }
    if (!coverStyle.isConnected) html.append(coverStyle);
    if (html.hasAttribute(COVER) !== ui.showing) html.toggleAttribute(COVER, ui.showing);
  }

  function setShowing(on) {
    ui.showing = on && ui.enabled;
    if (!ui.root) return;
    cover();
    $('.app').hidden = !ui.showing;
    $('.return').hidden = ui.showing || !ui.enabled;
    if (!ui.showing) closeLayer();
  }

  // Open a page of Apple's site in Apple view without reloading it (which
  // would stop the music): Apple's app follows clicks on its own links.
  function appleView(url) {
    setShowing(false);
    if (!url) return;
    try {
      const u = new URL(url, location.origin);
      if (u.origin !== location.origin) return;
      const a = document.createElement('a');
      a.href = u.pathname + u.search;
      a.style.display = 'none';
      document.body.append(a);
      a.click();
      a.remove();
    } catch (_) {}
  }

  // --- Navigation --------------------------------------------------------------

  // A route is {name, params}. Back and forward walk `nav.stack`; each entry
  // remembers where the page was scrolled to.
  const nav = { stack: [], at: -1, token: 0 };

  function routeKey(r) {
    return r.name + ':' + JSON.stringify(r.params || {});
  }

  function go(name, params, { replace = false } = {}) {
    const route = { name, params: params || {}, scroll: 0 };
    const cur = nav.stack[nav.at];
    if (cur) cur.scroll = $('main').scrollTop;
    if (cur && routeKey(cur) === routeKey(route) && !replace) {
      $('main').scrollTo({ top: 0, behavior: 'smooth' });
      return;
    }
    if (replace && cur) nav.stack[nav.at] = route;
    else {
      nav.stack = nav.stack.slice(0, nav.at + 1);
      nav.stack.push(route);
      if (nav.stack.length > 60) nav.stack.shift();
      nav.at = nav.stack.length - 1;
    }
    setShowing(true);
    showRoute(route);
  }
  function back() {
    if (nav.at <= 0) return;
    nav.stack[nav.at].scroll = $('main').scrollTop;
    nav.at -= 1;
    showRoute(nav.stack[nav.at]);
  }
  function forward() {
    if (nav.at >= nav.stack.length - 1) return;
    nav.stack[nav.at].scroll = $('main').scrollTop;
    nav.at += 1;
    showRoute(nav.stack[nav.at]);
  }
  const current = () => nav.stack[nav.at] || { name: 'now', params: {} };

  // Replace the current route's params without adding a history entry (the
  // search box uses this as you type).
  function setParams(params) {
    const cur = nav.stack[nav.at];
    if (cur) cur.params = Object.assign({}, cur.params, params);
  }

  // --- Command palette ----------------------------------------------------------

  function commands() {
    return [
      { label: 'Play / pause', icon: ICON.play, run: () => cmd('toggle') },
      { label: 'Next song', icon: ICON.next, run: () => cmd('next') },
      { label: 'Previous song', icon: ICON.prev, run: () => cmd('previous') },
      { label: 'Shuffle on / off', icon: ICON.shuffle, run: () => toggleShuffle() },
      { label: 'Repeat: off, all, one', icon: ICON.repeat, run: () => cycleRepeat() },
      { label: 'Now playing', icon: ICON.play, run: () => go('now') },
      { label: 'Up next', icon: ICON.list, run: () => go('queue') },
      { label: 'Lyrics', icon: ICON.lyrics, run: () => go('lyrics') },
      { label: 'Home', icon: ICON.home, run: () => go('home') },
      { label: 'New', icon: ICON.grid, run: () => go('new') },
      { label: 'Radio', icon: ICON.radio, run: () => go('radio') },
      { label: 'Library: recently added', icon: ICON.clock, run: () => go('lib', { tab: 'recent' }) },
      { label: 'Library: albums', icon: ICON.album, run: () => go('lib', { tab: 'albums' }) },
      { label: 'Library: artists', icon: ICON.artist, run: () => go('lib', { tab: 'artists' }) },
      { label: 'Library: songs', icon: ICON.note, run: () => go('lib', { tab: 'songs' }) },
      { label: 'Library: playlists', icon: ICON.playlist, run: () => go('lib', { tab: 'playlists' }) },
      { label: 'Library: music videos', icon: ICON.video, run: () => go('lib', { tab: 'videos' }) },
      { label: 'New playlist', icon: ICON.plus, run: () => newPlaylistDialog([]) },
      { label: 'Open mini player', icon: ICON.mini, run: () => send({ type: 'open', what: 'mini' }) },
      { label: 'Open settings', icon: ICON.gear, run: () => send({ type: 'open', what: 'settings' }) },
      { label: 'Apple view', icon: ICON.apple, run: () => setShowing(false) },
      authorized()
        ? { label: 'Sign out of Apple Music', icon: ICON.signin, run: () => signOut() }
        : { label: 'Sign in to Apple Music', icon: ICON.signin, run: () => signIn() },
      { label: 'Sleep timer: 15 minutes', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 15 }) },
      { label: 'Sleep timer: 30 minutes', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 30 }) },
      { label: 'Sleep timer: 1 hour', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 60 }) },
      { label: 'Sleep timer: off', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 0 }) },
    ];
  }

  function openPalette() {
    if (!ui.root) return;
    setShowing(true);
    let items = [];
    let selected = 0;
    const input = h('input', { type: 'text', placeholder: 'Search Apple Music or type a command', 'aria-label': 'Search Apple Music or type a command' });
    const box = h('div.items', { role: 'listbox' });
    const mark = () => {
      Array.from(box.children).forEach((b, i) => b.setAttribute('aria-selected', String(i === selected)));
      const el = box.children[selected];
      if (el) el.scrollIntoView({ block: 'nearest' });
    };
    const run = (i) => {
      const c = items[i];
      closeLayer();
      if (c) c.run();
    };
    const render = () => {
      const q = input.value.trim();
      const ql = q.toLowerCase();
      items = [];
      if (q) items.push({ label: `Search for “${q}”`, icon: ICON.search, key: '↵', run: () => go('search', { term: q }) });
      for (const c of commands()) if (!ql || c.label.toLowerCase().includes(ql)) items.push(c);
      if (ui.sleepUntil && (!ql || 'sleep timer'.includes(ql))) {
        const mins = Math.max(1, Math.round((ui.sleepUntil - Date.now()) / 60000));
        items.push({ label: `Sleep timer: pausing in ${mins} min`, icon: ICON.moon, run: () => {} });
      }
      selected = Math.min(selected, Math.max(0, items.length - 1));
      box.textContent = '';
      items.forEach((c, i) => {
        const b = h('button.item', { role: 'option', 'aria-selected': String(i === selected), html: c.icon });
        b.append(h('span', { text: c.label }));
        if (c.key) b.append(h('span.k', { text: c.key }));
        b.addEventListener('mouseenter', () => {
          selected = i;
          mark();
        });
        b.addEventListener('click', () => run(i));
        box.append(b);
      });
    };
    input.addEventListener('input', () => {
      selected = 0;
      render();
    });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown') { selected = Math.min(items.length - 1, selected + 1); mark(); e.preventDefault(); }
      else if (e.key === 'ArrowUp') { selected = Math.max(0, selected - 1); mark(); e.preventDefault(); }
      else if (e.key === 'Enter') { run(selected); e.preventDefault(); }
      else if (e.key === 'Escape') { closeLayer(); e.preventDefault(); }
      e.stopPropagation();
    });
    const pal = h('div.palette', { role: 'dialog', 'aria-label': 'Search and commands' },
      h('label', { html: ICON.search }, input, h('kbd', { text: 'esc' })),
      box,
      h('div.foot', null, h('span', null, h('kbd', { text: '↑↓' }), ' Move'), h('span', null, h('kbd', { text: '↵' }), ' Run'),
        h('span', { style: 'margin-left:auto;display:flex;align-items:center;gap:6px' }, h('span.dot', { style: 'width:8px;height:8px' }), 'rMhusic')));
    openLayer(pal, { scrim: true });
    render();
    input.focus();
  }

  // --- Settings from rMhusic -----------------------------------------------------

  function applyConfig(c) {
    if (!c) return;
    ui.enabled = !!c.ui;
    if (ui.root) {
      const light = c.theme === 'light' || (c.theme === 'system' && window.matchMedia('(prefers-color-scheme: light)').matches);
      ui.host.dataset.theme = light ? 'light' : 'dark';
    }
    setShowing(ui.enabled && (ui.showing || !!c.ui));
  }
  configure = applyConfig;
  sleepInfo = (until) => {
    ui.sleepUntil = typeof until === 'number' ? until : 0;
  };
