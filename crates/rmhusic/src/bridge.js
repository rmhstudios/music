// rMhusic's bridge, injected into music.apple.com.
//
// Reads what the page's own player is playing and reports it to rMhusic, and
// presses play, pause, next and previous on that player when rMhusic asks.
// The bridge itself makes no network requests (the rMhusic view in overlay/
// asks the page's player for music data). Everything is wrapped so that, if
// Apple changes the page, the bridge goes quiet instead of breaking playback.
//
// This is a fragment: rMhusic wraps it, with `CONFIG` and `overlay.js`, in
// one function, so `return` below stops the whole script.
  if (window.top !== window || window.__rmhusic) return;
  if (location.protocol !== 'https:' || location.hostname !== 'music.apple.com') return;

  const send = (msg) => {
    try {
      window.ipc.postMessage(JSON.stringify(msg));
    } catch (_) {}
  };

  // The page's player, when it has loaded.
  const player = () => {
    try {
      if (window.__rmhusicDemo) return window.__rmhusicDemo;
      const mk = window.MusicKit;
      return mk && typeof mk.getInstance === 'function' ? mk.getInstance() : null;
    } catch (_) {
      return null;
    }
  };

  const media = () => document.querySelector('audio, video');

  const artworkUrl = (a) => {
    if (!a) return null;
    if (typeof a === 'string') return a;
    if (typeof a.url !== 'string') return null;
    return a.url.replace('{w}', '512').replace('{h}', '512').replace('{f}', 'jpg');
  };

  const num = (x) => (typeof x === 'number' && isFinite(x) ? x : 0);

  function read() {
    const p = player();
    const item = p && p.nowPlayingItem;
    if (item) {
      const at = item.attributes || {};
      const ms = num(item.playbackDuration) || num(at.durationInMillis);
      return {
        id: String(item.id || ''),
        title: String(item.title || at.name || ''),
        artist: String(item.artistName || at.artistName || ''),
        album: String(item.albumName || at.albumName || ''),
        artwork: artworkUrl(item.artwork || at.artwork),
        duration: ms ? ms / 1000 : num(p.currentPlaybackDuration),
        position: num(p.currentPlaybackTime),
        playing: p.isPlaying === true,
      };
    }
    // Fallback: the Media Session metadata the page publishes for browsers.
    const ms = navigator.mediaSession;
    const meta = ms && ms.metadata;
    if (meta && meta.title) {
      const el = media();
      const arts = Array.from(meta.artwork || []);
      return {
        id: '',
        title: String(meta.title),
        artist: String(meta.artist || ''),
        album: String(meta.album || ''),
        artwork: arts.length ? String(arts[arts.length - 1].src || '') : null,
        duration: el ? num(el.duration) : 0,
        position: el ? num(el.currentTime) : 0,
        playing: el ? !el.paused : ms.playbackState === 'playing',
      };
    }
    return null;
  }

  // Report changes, position jumps, and a heartbeat every 15 s.
  let lastKey = '';
  let lastPos = 0;
  let lastAt = 0;
  let wasPlaying = false;
  function tick() {
    let t = null;
    try {
      t = read();
    } catch (_) {}
    const now = Date.now();
    const key = t ? [t.id, t.title, t.artist, t.album, t.playing, Math.round(t.duration)].join('\u0001') : '';
    const expected = lastPos + (wasPlaying ? (now - lastAt) / 1000 : 0);
    const jumped = t && Math.abs(t.position - expected) > 3;
    if (key !== lastKey || jumped || now - lastAt > 15000) {
      lastKey = key;
      lastPos = t ? t.position : 0;
      lastAt = now;
      wasPlaying = !!(t && t.playing);
      send({ type: 'state', track: t });
    }
    for (const f of listeners) {
      try {
        f(t);
      } catch (_) {}
    }
  }
  // The in-page UI (overlay.js) listens here; it is set up after this file.
  const listeners = [];
  let configure = () => {};
  let sleepInfo = () => {};
  setInterval(tick, 1000);

  const quietly = (x) => {
    if (x && typeof x.catch === 'function') x.catch(() => {});
  };

  function cmd(name, arg) {
    const p = player();
    try {
      if (p) {
        switch (name) {
          case 'play': return quietly(p.play());
          case 'pause': return quietly(p.pause());
          case 'toggle': return quietly(p.isPlaying ? p.pause() : p.play());
          case 'next': return quietly(p.skipToNextItem());
          case 'previous': return quietly(p.skipToPreviousItem());
          case 'stop': return quietly(p.stop());
          case 'seek': return quietly(p.seekToTime(arg));
        }
      }
    } catch (_) {}
    // Fallback: the page's media element (no next/previous there).
    const el = media();
    if (!el) return;
    try {
      if (name === 'play') quietly(el.play());
      else if (name === 'pause' || name === 'stop') el.pause();
      else if (name === 'toggle') el.paused ? quietly(el.play()) : el.pause();
      else if (name === 'seek') el.currentTime = arg;
    } catch (_) {}
  }

  Object.defineProperty(window, '__rmhusic', {
    value: Object.freeze({
      cmd: (name, arg) => {
        cmd(name, arg);
        setTimeout(tick, 300);
      },
      configure: (c) => configure(c),
      sleep: (until) => sleepInfo(until),
    }),
  });

  // Window shortcuts: zoom that rMhusic remembers, settings and mini player.
  window.addEventListener(
    'keydown',
    (e) => {
      const mod = e.ctrlKey || e.metaKey;
      if (!mod || e.altKey) return;
      let msg = null;
      if (!e.shiftKey && (e.key === '=' || e.key === '+')) msg = { type: 'zoom', dir: 'in' };
      else if (e.shiftKey && e.key === '+') msg = { type: 'zoom', dir: 'in' };
      else if (!e.shiftKey && e.key === '-') msg = { type: 'zoom', dir: 'out' };
      else if (!e.shiftKey && e.key === '0') msg = { type: 'zoom', dir: 'reset' };
      else if (!e.shiftKey && e.key === ',') msg = { type: 'open', what: 'settings' };
      else if (e.shiftKey && (e.key === 'M' || e.key === 'm')) msg = { type: 'open', what: 'mini' };
      if (msg) {
        e.preventDefault();
        e.stopPropagation();
        send(msg);
      }
    },
    true,
  );
