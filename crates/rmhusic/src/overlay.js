// rMhusic's own interface, drawn over Apple's page.
//
// Apple's page keeps running underneath and does the playing; this reads
// the page's player (through bridge.js) and presses its controls. It is a
// fragment that runs after bridge.js, in the same function: it uses `CONFIG`,
// `player`, `read`, `cmd`, `send`, `listeners`, `configure` and `sleepInfo`.
//
// "Apple view" hides it and shows Apple's page as is, for signing in and for
// anything this interface doesn't cover yet. Nothing here uses innerHTML for
// data from the page: text goes in with textContent.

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
  };

  const CSS = `
:host {
  all: initial;
  --accent: #FF5C66; --on-accent: #111113;
  --bg: #111113; --surface: #18181B; --raised: #1E1E22; --line: #222226;
  --text: #F2F2F3; --text2: #A1A1A8; --text3: #8A8A92; --track: #2A2A2F;
}
:host([data-theme="light"]) {
  --on-accent: #161618;
  --bg: #F6F5F3; --surface: #FFFFFF; --raised: #ECEAE6; --line: #E2E0DC;
  --text: #161618; --text2: #4A4A52; --text3: #5E5E66; --track: #E2E0DC;
}
* { box-sizing: border-box; }
button { font: inherit; color: inherit; background: none; border: 0; padding: 0; cursor: pointer; }
button:focus-visible, input:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
svg { width: 18px; height: 18px; display: block; }
.app {
  position: fixed; inset: 0; z-index: 2147483646; display: grid;
  grid-template-columns: 220px minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto;
  background: var(--bg); color: var(--text);
  font: 14px/1.4 Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif;
  -webkit-font-smoothing: antialiased;
}
.app[hidden] { display: none; }
.side { grid-row: 1 / 3; padding: 28px 16px; display: flex; flex-direction: column; gap: 24px; border-right: 1px solid var(--line); overflow: auto; }
.brand { display: flex; align-items: center; gap: 10px; padding: 0 10px; font-size: 17px; font-weight: 700; letter-spacing: -0.02em; }
.dot { width: 12px; height: 12px; border-radius: 50%; background: var(--accent); }
.find { display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 12px; border-radius: 8px; background: var(--raised); color: var(--text3); font-size: 13px; }
.find svg { width: 15px; height: 15px; }
.find kbd { margin-left: auto; font: inherit; font-size: 11px; }
.group { display: flex; flex-direction: column; gap: 2px; }
.label { font-size: 11px; font-weight: 600; letter-spacing: .08em; text-transform: uppercase; color: var(--text3); padding: 0 10px 8px; }
.nav { text-align: left; padding: 8px 10px; border-radius: 6px; color: var(--text2); }
.nav:hover { color: var(--text); }
.nav[aria-current="page"] { color: var(--text); background: var(--raised); font-weight: 500; }
.nav.out { display: flex; align-items: center; justify-content: space-between; }
.nav.out svg { width: 13px; height: 13px; opacity: .7; }
.side .tail { margin-top: auto; }
main { min-width: 0; min-height: 0; overflow: auto; position: relative; }
.view { min-height: 100%; }
.view[hidden] { display: none; }
.now { display: flex; align-items: center; gap: clamp(32px, 6vw, 80px); padding: 48px clamp(32px, 7vw, 104px); background: var(--tint, var(--bg)); transition: background .6s ease; }
.now .art { width: min(440px, 38vw); aspect-ratio: 1; flex: none; border-radius: 10px; background: var(--raised) center / cover no-repeat; box-shadow: 0 30px 60px rgba(0,0,0,.35); }
.now .col { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 30px; }
.eyebrow { font-size: 12px; font-weight: 600; letter-spacing: .08em; text-transform: uppercase; color: var(--text2); }
.title { margin: 0; font-size: clamp(28px, 3.6vw, 56px); line-height: 1.05; font-weight: 700; letter-spacing: -0.035em; overflow-wrap: anywhere; }
.artist { font-size: clamp(18px, 2vw, 24px); font-weight: 300; color: var(--text2); }
.bar-track { height: 4px; border-radius: 2px; background: var(--track); cursor: pointer; position: relative; }
.bar-fill { height: 100%; border-radius: 2px; background: var(--text); width: 0; }
.times { display: flex; justify-content: space-between; font-size: 12px; color: var(--text3); font-variant-numeric: tabular-nums; margin-top: 8px; }
.controls { display: flex; align-items: center; gap: 32px; }
.controls .big svg { width: 28px; height: 28px; }
.playbtn { width: 64px; height: 64px; border-radius: 50%; background: var(--accent); color: var(--on-accent); display: flex; align-items: center; justify-content: center; }
.playbtn svg { width: 24px; height: 24px; }
.upnext { display: flex; align-items: center; gap: 12px; padding-top: 20px; border-top: 1px solid var(--line); text-align: left; }
.thumb { width: 40px; height: 40px; flex: none; border-radius: 4px; background: var(--raised) center / cover no-repeat; }
.empty { height: 100%; min-height: 420px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; padding: 40px; text-align: center; }
.empty h1 { margin: 0; font-size: 28px; letter-spacing: -0.02em; }
.empty p { margin: 0; max-width: 420px; color: var(--text2); }
.pill { height: 36px; padding: 0 16px; border-radius: 18px; background: var(--raised); font-size: 13px; font-weight: 500; }
.pill.accent { background: var(--accent); color: var(--on-accent); }
.queue { padding: 44px 48px; display: flex; flex-direction: column; gap: 24px; }
.queue h1 { margin: 0; font-size: 34px; font-weight: 700; letter-spacing: -0.025em; }
.sub { font-size: 13px; color: var(--text3); }
ol { margin: 0; padding: 0; list-style: none; }
.row { width: 100%; display: flex; align-items: center; gap: 16px; height: 52px; padding: 0 12px; border-radius: 8px; border-bottom: 1px solid var(--line); text-align: left; }
.row:hover { background: var(--raised); }
.row .n { width: 22px; font-size: 13px; color: var(--text3); text-align: right; font-variant-numeric: tabular-nums; }
.row .thumb { width: 36px; height: 36px; }
.row .meta { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.row .t, .row .a { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.row .a, .row .d { font-size: 12px; color: var(--text3); }
.player { grid-column: 2; height: 80px; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) minmax(0, 1fr); align-items: center; gap: 24px; padding: 0 24px; border-top: 1px solid var(--line); background: var(--surface); }
.player[hidden] { display: none; }
.who { display: flex; align-items: center; gap: 12px; min-width: 0; text-align: left; }
.who .thumb { width: 48px; height: 48px; }
.who .meta { min-width: 0; display: flex; flex-direction: column; }
.who .t { font-size: 13px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.who .a { font-size: 12px; color: var(--text3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.mid { display: flex; flex-direction: column; align-items: center; gap: 8px; }
.mid .controls { gap: 22px; }
.mid .playbtn { width: 36px; height: 36px; }
.mid .playbtn svg { width: 16px; height: 16px; }
.mid .line { width: 100%; max-width: 460px; display: flex; align-items: center; gap: 10px; font-size: 11px; color: var(--text3); font-variant-numeric: tabular-nums; }
.mid .bar-track { flex: 1; height: 3px; }
.right { display: flex; justify-content: flex-end; gap: 18px; color: var(--text2); }
.right button:hover, .icon:hover { color: var(--text); }
.scrim { position: fixed; inset: 0; z-index: 2147483647; background: rgba(0,0,0,.55); display: flex; justify-content: center; padding-top: 12vh; }
.scrim[hidden] { display: none; }
.palette { width: min(640px, calc(100vw - 48px)); align-self: flex-start; background: var(--surface); color: var(--text); border: 1px solid var(--line); border-radius: 14px; box-shadow: 0 40px 80px rgba(0,0,0,.5); overflow: hidden; font: 14px/1.4 Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif; }
.palette label { height: 60px; display: flex; align-items: center; gap: 12px; padding: 0 20px; border-bottom: 1px solid var(--line); color: var(--text3); }
.palette input { flex: 1; min-width: 0; border: 0; outline: none; background: transparent; font: inherit; font-size: 18px; color: var(--text); }
.palette .items { max-height: 50vh; overflow: auto; padding: 8px; }
.item { width: 100%; display: flex; align-items: center; gap: 14px; height: 40px; padding: 0 12px; border-radius: 8px; text-align: left; }
.item[aria-selected="true"] { background: var(--raised); }
.item svg { width: 16px; height: 16px; color: var(--text2); }
.item .k { margin-left: auto; font-size: 12px; color: var(--text3); }
.palette .foot { height: 40px; display: flex; align-items: center; gap: 18px; padding: 0 20px; border-top: 1px solid var(--line); font-size: 12px; color: var(--text3); }
kbd { font: inherit; font-size: 11px; padding: 2px 6px; border-radius: 4px; background: var(--raised); color: var(--text2); }
.return { position: fixed; right: 16px; top: 16px; z-index: 2147483646; display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 16px 0 12px; border-radius: 20px; background: #18181B; color: #F2F2F3; font: 500 13px/1 Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif; box-shadow: 0 10px 30px rgba(0,0,0,.35); }
.return[hidden] { display: none; }
.return .dot { width: 10px; height: 10px; }
@media (max-width: 760px) {
  .app { grid-template-columns: minmax(0, 1fr); }
  .side { display: none; }
  .player { grid-column: 1; grid-template-columns: minmax(0, 1fr) auto; }
  .player .right, .mid .line { display: none; }
  .now { flex-direction: column; align-items: stretch; padding: 24px 32px; gap: 24px; }
  .now .art { width: 100%; }
  .controls { justify-content: space-between; }
}
@media (prefers-reduced-motion: reduce) { .now { transition: none; } }
`;

  const HTML = `
<div class="app" part="app">
  <aside class="side" aria-label="rMhusic">
    <div class="brand"><span class="dot" aria-hidden="true"></span>rMhusic</div>
    <button class="find" data-act="palette">${ICON.search}Search<kbd data-mod></kbd></button>
    <div class="group"><span class="label">Listening</span>
      <button class="nav" data-view="now">Now playing</button>
      <button class="nav" data-view="queue">Up next</button>
    </div>
    <div class="group"><span class="label">Apple Music</span>
      <button class="nav out" data-go="browse">Browse${ICON.apple}</button>
      <button class="nav out" data-go="new">New releases${ICON.apple}</button>
      <button class="nav out" data-go="radio">Radio${ICON.apple}</button>
    </div>
    <div class="group"><span class="label">Library</span>
      <button class="nav out" data-go="library/recently-added">Recently added${ICON.apple}</button>
      <button class="nav out" data-go="library/albums">Albums${ICON.apple}</button>
      <button class="nav out" data-go="library/artists">Artists${ICON.apple}</button>
      <button class="nav out" data-go="library/songs">Songs${ICON.apple}</button>
      <button class="nav out" data-go="library/playlist">Playlists${ICON.apple}</button>
    </div>
    <div class="group tail">
      <button class="nav" data-act="apple">Apple view</button>
      <button class="nav" data-act="settings">Settings</button>
    </div>
  </aside>
  <main>
    <section class="view now" data-name="now" aria-label="Now playing">
      <div class="art" role="img" aria-label="Cover art"></div>
      <div class="col">
        <div style="display:flex;flex-direction:column;gap:10px">
          <span class="eyebrow" data-f="from"></span>
          <h1 class="title" data-f="title"></h1>
          <span class="artist" data-f="artist"></span>
        </div>
        <div><div class="bar-track" data-seek><div class="bar-fill"></div></div>
          <div class="times"><span data-f="pos">0:00</span><span data-f="left"></span></div></div>
        <div class="controls">
          <button class="big icon" data-cmd="previous" aria-label="Previous">${ICON.prev}</button>
          <button class="playbtn" data-cmd="toggle" aria-label="Play">${ICON.play}</button>
          <button class="big icon" data-cmd="next" aria-label="Next">${ICON.next}</button>
        </div>
        <button class="upnext" data-view="queue" hidden>
          <span class="thumb"></span>
          <span style="display:flex;flex-direction:column;gap:2px;min-width:0">
            <span class="eyebrow" style="font-size:11px">Up next</span>
            <span data-f="next"></span>
          </span>
        </button>
      </div>
    </section>
    <section class="view empty" data-name="idle" hidden>
      <span class="dot" style="width:16px;height:16px" aria-hidden="true"></span>
      <h1 data-f="idle-title">Nothing playing</h1>
      <p data-f="idle-text">Search, or pick something in Apple view, and it shows up here.</p>
      <div style="display:flex;gap:8px;margin-top:8px">
        <button class="pill accent" data-act="palette">Search</button>
        <button class="pill" data-act="apple">Apple view</button>
      </div>
    </section>
    <section class="view queue" data-name="queue" hidden aria-label="Up next">
      <header style="display:flex;align-items:flex-end;justify-content:space-between;gap:24px">
        <div style="display:flex;flex-direction:column;gap:6px"><h1>Up next</h1><span class="sub" data-f="qsub"></span></div>
      </header>
      <ol data-f="qlist"></ol>
    </section>
  </main>
  <footer class="player" aria-label="Player">
    <button class="who" data-view="now"><span class="thumb"></span><span class="meta"><span class="t" data-f="title"></span><span class="a" data-f="artist"></span></span></button>
    <div class="mid">
      <div class="controls">
        <button class="icon" data-cmd="previous" aria-label="Previous">${ICON.prev}</button>
        <button class="playbtn" data-cmd="toggle" aria-label="Play">${ICON.play}</button>
        <button class="icon" data-cmd="next" aria-label="Next">${ICON.next}</button>
      </div>
      <div class="line"><span data-f="pos">0:00</span><div class="bar-track" data-seek><div class="bar-fill"></div></div><span data-f="dur">0:00</span></div>
    </div>
    <div class="right">
      <button data-view="queue" aria-label="Up next">${ICON.list}</button>
      <button data-act="mini" aria-label="Mini player">${ICON.mini}</button>
    </div>
  </footer>
</div>
<div class="scrim" hidden>
  <div class="palette" role="dialog" aria-label="Search and commands">
    <label>${ICON.search}<input type="text" placeholder="Search Apple Music or type a command" aria-label="Search Apple Music or type a command"><kbd>esc</kbd></label>
    <div class="items" role="listbox"></div>
    <div class="foot"><span><kbd>↑↓</kbd> Move</span><span><kbd>↵</kbd> Run</span><span style="margin-left:auto;display:flex;align-items:center;gap:6px"><span class="dot" style="width:8px;height:8px"></span>rMhusic</span></div>
  </div>
</div>
<button class="return" hidden><span class="dot" aria-hidden="true"></span>rMhusic view</button>
`;

  const ui = {
    host: null,
    root: null,
    enabled: !!(CONFIG && CONFIG.ui),
    showing: !!(CONFIG && CONFIG.ui),
    view: 'now',
    track: null,
    lastQueueKey: '',
    sleepUntil: 0,
  };

  const $ = (sel) => ui.root.querySelector(sel);
  const $$ = (sel) => Array.from(ui.root.querySelectorAll(sel));
  const setText = (f, text) => $$(`[data-f="${f}"]`).forEach((el) => (el.textContent = text));
  const isMac = /Mac/.test(navigator.platform || '');

  const fmt = (s) => {
    s = Math.max(0, Math.floor(s || 0));
    const m = Math.floor(s / 60);
    const r = String(s % 60).padStart(2, '0');
    return m >= 60 ? `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:${r}` : `${m}:${r}`;
  };
  const safeImage = (u) => (typeof u === 'string' && /^https:\/\/[a-z0-9.-]+\.mzstatic\.com\//i.test(u) ? u : '');
  const bg = (el, url) => {
    const u = safeImage(url);
    el.style.backgroundImage = u ? `url("${u}")` : '';
  };
  const small = (url, size) => (url ? url.replace(/\d+x\d+(bb)?/, `${size}x${size}$1`) : url);

  // A muted tint from the cover, when the image server allows reading it.
  let tintFor = '';
  function tint(url) {
    const u = safeImage(url);
    if (!u || u === tintFor) return;
    tintFor = u;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      try {
        const c = document.createElement('canvas');
        c.width = c.height = 8;
        const g = c.getContext('2d');
        g.drawImage(img, 0, 0, 8, 8);
        const d = g.getImageData(0, 0, 8, 8).data;
        let r = 0, gr = 0, b = 0;
        for (let i = 0; i < d.length; i += 4) { r += d[i]; gr += d[i + 1]; b += d[i + 2]; }
        const n = d.length / 4;
        const dark = ui.host.dataset.theme !== 'light';
        const mix = dark ? 0.28 : 0.18;
        const base = dark ? 17 : 246;
        const m = (x) => Math.round(base + (x / n - base) * mix);
        $('.now').style.setProperty('--tint', `rgb(${m(r)}, ${m(gr)}, ${m(b)})`);
      } catch (_) {
        $('.now').style.removeProperty('--tint');
      }
    };
    img.onerror = () => $('.now').style.removeProperty('--tint');
    img.src = u;
  }

  function queueItems() {
    const p = player();
    try {
      const q = p && p.queue;
      if (!q) return [];
      const items = Array.from(q.items || []);
      const pos = typeof q.position === 'number' ? q.position : -1;
      return items.slice(pos + 1, pos + 101).map((it, k) => {
        const at = it.attributes || {};
        const art = it.artwork || at.artwork;
        const url = art && typeof art.url === 'string' ? art.url.replace('{w}', '96').replace('{h}', '96').replace('{f}', 'jpg') : '';
        const ms = (typeof it.playbackDuration === 'number' && it.playbackDuration) || at.durationInMillis || 0;
        return {
          index: pos + 1 + k,
          title: String(it.title || at.name || ''),
          artist: String(it.artistName || at.artistName || ''),
          art: url,
          duration: ms / 1000,
        };
      });
    } catch (_) {
      return [];
    }
  }

  function renderQueue() {
    const items = queueItems();
    const key = items.map((i) => i.index + i.title).join('|');
    const next = items[0];
    const up = $('.upnext');
    up.hidden = !next;
    if (next) {
      setText('next', `${next.title}${next.artist ? ' · ' + next.artist : ''}`);
      bg(up.querySelector('.thumb'), next.art);
    }
    if (key === ui.lastQueueKey) return;
    ui.lastQueueKey = key;
    const total = items.reduce((s, i) => s + i.duration, 0);
    setText('qsub', items.length ? `${items.length} song${items.length === 1 ? '' : 's'} · ${Math.round(total / 60)} min` : 'Nothing queued after this song.');
    const ol = $('[data-f="qlist"]');
    ol.textContent = '';
    items.forEach((it, k) => {
      const li = document.createElement('li');
      const b = document.createElement('button');
      b.className = 'row';
      b.setAttribute('aria-label', `Play ${it.title}`);
      const n = document.createElement('span');
      n.className = 'n';
      n.textContent = String(k + 1);
      const th = document.createElement('span');
      th.className = 'thumb';
      bg(th, it.art);
      const meta = document.createElement('span');
      meta.className = 'meta';
      const t = document.createElement('span');
      t.className = 't';
      t.textContent = it.title;
      const a = document.createElement('span');
      a.className = 'a';
      a.textContent = it.artist;
      meta.append(t, a);
      const d = document.createElement('span');
      d.className = 'd';
      d.textContent = it.duration ? fmt(it.duration) : '';
      b.append(n, th, meta, d);
      b.addEventListener('click', () => {
        try {
          const p = player();
          if (p && typeof p.changeToMediaAtIndex === 'function') {
            const r = p.changeToMediaAtIndex(it.index);
            if (r && r.catch) r.catch(() => {});
          }
        } catch (_) {}
      });
      li.append(b);
      ol.append(li);
    });
  }

  function signedIn() {
    try {
      const p = player();
      return !p || p.isAuthorized !== false;
    } catch (_) {
      return true;
    }
  }

  function render(t) {
    if (!ui.root) return;
    ui.track = t;
    const has = !!t;
    $$('.playbtn').forEach((b) => {
      b.innerHTML = has && t.playing ? ICON.pause : ICON.play;
      b.setAttribute('aria-label', has && t.playing ? 'Pause' : 'Play');
    });
    $('.player').hidden = !has || ui.view === 'now';
    if (has) {
      setText('title', t.title);
      setText('artist', t.artist);
      setText('from', t.album ? `Playing from ${t.album}` : 'Now playing');
      setText('pos', fmt(t.position));
      setText('dur', fmt(t.duration));
      setText('left', t.duration ? '−' + fmt(t.duration - t.position) : '');
      const pct = t.duration ? Math.min(100, (t.position / t.duration) * 100) : 0;
      $$('.bar-fill').forEach((f) => (f.style.width = pct + '%'));
      bg($('.now .art'), t.artwork);
      $$('.who .thumb').forEach((el) => bg(el, small(t.artwork, 96)));
      tint(t.artwork);
    } else if (!signedIn()) {
      setText('idle-title', 'Sign in to Apple Music');
      setText('idle-text', 'Sign in once in Apple view; rMhusic remembers it.');
    } else {
      setText('idle-title', 'Nothing playing');
      setText('idle-text', 'Search, or pick something in Apple view, and it shows up here.');
    }
    showView(ui.view);
    renderQueue();
  }

  function showView(name) {
    ui.view = name;
    const has = !!ui.track;
    $('[data-name="now"]').hidden = !(name === 'now' && has);
    $('[data-name="idle"]').hidden = !(name === 'now' && !has);
    $('[data-name="queue"]').hidden = name !== 'queue';
    $('.player').hidden = !has || name === 'now';
    $$('.nav[data-view]').forEach((b) => (b.getAttribute('data-view') === name ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current')));
  }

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
    if (!ui.showing) closePalette();
  }

  // Go to a page of Apple's site without reloading it (which would stop the
  // music): click the page's own link when there is one.
  function go(path) {
    setShowing(false);
    try {
      const store = (location.pathname.split('/')[1] || 'us').slice(0, 2);
      const full = path.startsWith('library/') ? '/' + path : `/${store}/${path}`;
      const link = Array.from(document.querySelectorAll('a[href]')).find((a) => {
        const h = a.getAttribute('href') || '';
        return h === full || h.endsWith(full) || h.endsWith('/' + path);
      });
      if (link) link.click();
      else location.assign(full);
    } catch (_) {}
  }

  function search(term) {
    setShowing(false);
    try {
      const store = (location.pathname.split('/')[1] || 'us').slice(0, 2);
      const input = document.querySelector('input[type="search"]');
      if (input) {
        input.focus();
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
        setter.call(input, term);
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form ? input.form.requestSubmit() : input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }));
      } else {
        location.assign(`/${store}/search?term=${encodeURIComponent(term)}`);
      }
    } catch (_) {}
  }

  // --- Command palette --------------------------------------------------------

  const COMMANDS = [
    { label: 'Play / pause', icon: ICON.play, run: () => cmd('toggle') },
    { label: 'Next song', icon: ICON.next, run: () => cmd('next') },
    { label: 'Previous song', icon: ICON.prev, run: () => cmd('previous') },
    { label: 'Show now playing', icon: ICON.play, run: () => { setShowing(true); showView('now'); } },
    { label: 'Show up next', icon: ICON.list, run: () => { setShowing(true); showView('queue'); } },
    { label: 'Open mini player', icon: ICON.mini, run: () => send({ type: 'open', what: 'mini' }) },
    { label: 'Open settings', icon: ICON.gear, run: () => send({ type: 'open', what: 'settings' }) },
    { label: 'Apple view', icon: ICON.apple, run: () => setShowing(false) },
    { label: 'Sleep timer: 15 minutes', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 15 }) },
    { label: 'Sleep timer: 30 minutes', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 30 }) },
    { label: 'Sleep timer: 1 hour', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 60 }) },
    { label: 'Sleep timer: off', icon: ICON.moon, run: () => send({ type: 'sleep', minutes: 0 }) },
  ];
  let paletteItems = [];
  let selected = 0;

  function paletteRender() {
    const q = $('.palette input').value.trim();
    const ql = q.toLowerCase();
    paletteItems = [];
    if (q) paletteItems.push({ label: `Search Apple Music for “${q}”`, icon: ICON.search, key: '↵', run: () => search(q) });
    for (const c of COMMANDS) if (!ql || c.label.toLowerCase().includes(ql)) paletteItems.push(c);
    if (ui.sleepUntil && (!ql || 'sleep timer'.includes(ql))) {
      const mins = Math.max(1, Math.round((ui.sleepUntil - Date.now()) / 60000));
      paletteItems.push({ label: `Sleep timer: pausing in ${mins} min`, icon: ICON.moon, run: () => {} });
    }
    selected = Math.min(selected, Math.max(0, paletteItems.length - 1));
    const box = $('.palette .items');
    box.textContent = '';
    paletteItems.forEach((c, i) => {
      const b = document.createElement('button');
      b.className = 'item';
      b.setAttribute('role', 'option');
      b.setAttribute('aria-selected', String(i === selected));
      b.innerHTML = c.icon;
      const l = document.createElement('span');
      l.textContent = c.label;
      b.append(l);
      if (c.key) {
        const k = document.createElement('span');
        k.className = 'k';
        k.textContent = c.key;
        b.append(k);
      }
      b.addEventListener('mouseenter', () => { selected = i; paletteMark(); });
      b.addEventListener('click', () => paletteRun(i));
      box.append(b);
    });
  }
  function paletteMark() {
    $$('.palette .item').forEach((b, i) => b.setAttribute('aria-selected', String(i === selected)));
    const el = $$('.palette .item')[selected];
    if (el) el.scrollIntoView({ block: 'nearest' });
  }
  function paletteRun(i) {
    const c = paletteItems[i];
    closePalette();
    if (c) c.run();
  }
  function openPalette() {
    if (!ui.root) return;
    $('.scrim').hidden = false;
    const input = $('.palette input');
    input.value = '';
    selected = 0;
    paletteRender();
    input.focus();
  }
  function closePalette() {
    if (ui.root) $('.scrim').hidden = true;
  }

  // --- Setup -------------------------------------------------------------------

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

  function seekFrom(e) {
    const t = ui.track;
    const bar = e.currentTarget;
    if (!t || !t.duration) return;
    const r = bar.getBoundingClientRect();
    const f = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    cmd('seek', f * t.duration);
  }

  function mount() {
    if (ui.host || !document.body) return;
    const host = document.createElement('rmhusic-ui');
    const root = host.attachShadow({ mode: 'closed' });
    const style = document.createElement('style');
    style.textContent = CSS;
    const tpl = document.createElement('template');
    tpl.innerHTML = HTML;
    root.append(style, tpl.content);
    document.documentElement.append(host);
    ui.host = host;
    ui.root = root;
    $$('[data-mod]').forEach((k) => (k.textContent = isMac ? '⌘K' : 'Ctrl K'));
    root.addEventListener('click', (e) => {
      const el = e.target.closest('[data-view],[data-cmd],[data-act],[data-go]');
      if (!el) return;
      if (el.dataset.view) showView(el.dataset.view);
      else if (el.dataset.cmd) cmd(el.dataset.cmd);
      else if (el.dataset.go) go(el.dataset.go);
      else if (el.dataset.act === 'palette') openPalette();
      else if (el.dataset.act === 'apple') setShowing(false);
      else if (el.dataset.act === 'settings') send({ type: 'open', what: 'settings' });
      else if (el.dataset.act === 'mini') send({ type: 'open', what: 'mini' });
    });
    $$('[data-seek]').forEach((b) => b.addEventListener('click', seekFrom));
    $('.return').addEventListener('click', () => setShowing(true));
    $('.scrim').addEventListener('click', (e) => { if (e.target === e.currentTarget) closePalette(); });
    const input = $('.palette input');
    input.addEventListener('input', () => { selected = 0; paletteRender(); });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown') { selected = Math.min(paletteItems.length - 1, selected + 1); paletteMark(); e.preventDefault(); }
      else if (e.key === 'ArrowUp') { selected = Math.max(0, selected - 1); paletteMark(); e.preventDefault(); }
      else if (e.key === 'Enter') { paletteRun(selected); e.preventDefault(); }
      else if (e.key === 'Escape') { closePalette(); e.preventDefault(); }
      e.stopPropagation();
    });
    applyConfig(CONFIG);
    setShowing(ui.enabled);
    render(null);
  }

  // Ctrl/⌘ K opens the palette from anywhere; Esc closes it.
  window.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && (e.key === 'k' || e.key === 'K')) {
      if (!ui.enabled) return;
      e.preventDefault();
      e.stopPropagation();
      setShowing(true);
      openPalette();
    }
  }, true);

  listeners.push(render);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount);
  else mount();
  // Apple's app may replace parts of the document; stay mounted, and keep
  // its page hidden while ours shows.
  setInterval(() => {
    if (!ui.host) return;
    if (!ui.host.isConnected) document.documentElement.append(ui.host);
    cover();
  }, 2000);
