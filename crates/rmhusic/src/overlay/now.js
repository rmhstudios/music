// Now playing, the player bar, Up next and lyrics. `render` runs every second
// with what the page's player is doing (from bridge.js).

  // The playing item, in the same shape as everything else.
  function currentItem() {
    const p = player();
    const it = p && p.nowPlayingItem;
    if (!it) return null;
    const at = it.attributes || {};
    const pp = it.playParams || at.playParams || {};
    const library = !!pp.isLibrary || /^i\./.test(String(it.id || ''));
    const kindName = String(it.type || pp.kind || '');
    const kind = /video/i.test(kindName) ? 'video' : /station/i.test(kindName) ? 'station' : 'song';
    return {
      id: String(it.id || ''),
      type: library ? 'library-songs' : kind === 'video' ? 'music-videos' : 'songs',
      kind,
      library,
      title: String(it.title || at.name || ''),
      subtitle: String(it.artistName || at.artistName || ''),
      artist: String(it.artistName || at.artistName || ''),
      album: String(it.albumName || at.albumName || ''),
      artwork: it.artwork || at.artwork || null,
      duration: (it.playbackDuration || at.durationInMillis || 0) / 1000,
      explicit: at.contentRating === 'explicit',
      catalogId: String(pp.catalogId || (library ? '' : it.id || '')),
      url: typeof at.url === 'string' ? at.url : '',
      playable: true,
      raw: { id: it.id, type: library ? 'library-songs' : 'songs', attributes: at, relationships: it.relationships },
    };
  }

  const nowState = { id: '', loved: 0, queueKey: '' };

  function paintModes() {
    if (!ui.root) return;
    const sh = shuffleOn();
    const rp = repeatMode();
    $$('[data-mode="shuffle"]').forEach((b) => {
      b.classList.toggle('on', sh);
      b.setAttribute('aria-pressed', String(sh));
    });
    $$('[data-mode="repeat"]').forEach((b) => {
      b.classList.toggle('on', rp !== 0);
      b.innerHTML = rp === 1 ? ICON.repeat1 : ICON.repeat;
      b.setAttribute('aria-label', rp === 1 ? 'Repeat one' : rp === 2 ? 'Repeat all' : 'Repeat off');
    });
    const v = volume();
    const muted = (() => {
      const p = player();
      return !!(p && p.isMuted) || v === 0;
    })();
    $$('.vol .bar-fill').forEach((f) => (f.style.width = (muted ? 0 : v * 100) + '%'));
    $$('[data-act="mute"]').forEach((b) => (b.innerHTML = muted ? ICON.muted : ICON.volume));
  }

  // Mark the playing song in any list on screen.
  function paintPlaying() {
    if (!ui.root) return;
    const it = currentItem();
    const ids = it ? [it.id, it.catalogId].filter(Boolean) : [];
    $$('.track.playing').forEach((r) => r.classList.remove('playing'));
    if (!ids.length) return;
    for (const id of ids) {
      $$(`.track[data-id="${CSS.escape(id)}"], .track[data-cid="${CSS.escape(id)}"]`).forEach((r) => r.classList.add('playing'));
    }
  }

  function paintLove() {
    $$('[data-act="love"]').forEach((b) => {
      b.innerHTML = nowState.loved === 1 ? ICON.heartOn : ICON.heart;
      b.classList.toggle('on', nowState.loved === 1);
      b.setAttribute('aria-pressed', String(nowState.loved === 1));
    });
  }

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
        ui.host.style.setProperty('--tint', `rgb(${m(r)}, ${m(gr)}, ${m(b)})`);
      } catch (_) {
        ui.host.style.removeProperty('--tint');
      }
    };
    img.onerror = () => ui.host.style.removeProperty('--tint');
    img.src = u;
  }

  function render(t) {
    if (!ui.root) return;
    const had = !!ui.track;
    ui.track = t;
    const has = !!t;
    if (had !== has && current().name === 'now') showRoute(current());
    $$('.playbtn').forEach((b) => {
      b.innerHTML = has && t.playing ? ICON.pause : ICON.play;
      b.setAttribute('aria-label', has && t.playing ? 'Pause' : 'Play');
    });
    const route = current().name;
    $('.player').hidden = !has || route === 'now';
    $('.now').hidden = route !== 'now' || !has;
    $('.now-empty').hidden = route !== 'now' || has;
    if (has) {
      setText('title', t.title);
      setText('artist', t.artist);
      setText('from', t.album ? `Playing from ${t.album}` : 'Now playing');
      if (!dragging) {
        setText('pos', fmt(t.position));
        setText('left', t.duration ? '−' + fmt(t.duration - t.position) : '');
        const pct = t.duration ? Math.min(100, (t.position / t.duration) * 100) : 0;
        $$('[data-seek] .bar-fill').forEach((f) => (f.style.width = pct + '%'));
      }
      setText('dur', fmt(t.duration));
      const it = currentItem();
      const key = t.id || t.title + t.artist;
      if (key !== nowState.id) {
        nowState.id = key;
        nowState.loved = 0;
        paintLove();
        const big = $('.now > .art');
        big.replaceWith(artEl(it || { artwork: t.artwork ? { url: t.artwork } : null, kind: 'song' }, 480, { eager: true }));
        $$('.who .art').forEach((el) => el.replaceWith(artEl(it || { kind: 'song' }, 56, { eager: true })));
        tint(it && artUrl(it.artwork, 64));
        $('.video-note').hidden = !(it && it.kind === 'video');
        if (it && authorized()) ratingOf(it).then((v) => {
          if (nowState.id === key) {
            nowState.loved = v;
            paintLove();
          }
        });
        paintPlaying();
        if (route === 'lyrics') showRoute(current());
      }
    }
    renderUpNext();
    if (route === 'queue') {
      const k = queueKey();
      if (k !== nowState.queueKey) showRoute(current());
    }
    paintModes();
  }

  // --- Seeking and the volume slider ---------------------------------------------

  let dragging = false;
  function slider(el, onMove, onDone) {
    const at = (e) => {
      const r = el.getBoundingClientRect();
      return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    };
    el.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      dragging = true;
      el.setPointerCapture(e.pointerId);
      onMove(at(e));
      const move = (ev) => onMove(at(ev));
      const up = (ev) => {
        dragging = false;
        el.removeEventListener('pointermove', move);
        el.removeEventListener('pointerup', up);
        el.removeEventListener('pointercancel', up);
        onDone(at(ev));
      };
      el.addEventListener('pointermove', move);
      el.addEventListener('pointerup', up);
      el.addEventListener('pointercancel', up);
    });
  }
  function setupSliders() {
    $$('[data-seek]').forEach((bar) => slider(bar, (f) => {
      const t = ui.track;
      if (!t || !t.duration) return;
      $$('[data-seek] .bar-fill').forEach((x) => (x.style.width = f * 100 + '%'));
      setText('pos', fmt(f * t.duration));
    }, (f) => {
      const t = ui.track;
      if (t && t.duration) cmd('seek', f * t.duration);
    }));
    $$('.vol .bar-track').forEach((bar) => slider(bar, (f) => {
      $$('.vol .bar-fill').forEach((x) => (x.style.width = f * 100 + '%'));
      setVolume(f);
    }, (f) => setVolume(f)));
  }
  let lastVolume = 1;
  function toggleMute() {
    const v = volume();
    if (v > 0) {
      lastVolume = v;
      setVolume(0);
    } else setVolume(lastVolume || 1);
  }

  // --- Up next --------------------------------------------------------------------------

  function queueItems() {
    const p = player();
    try {
      const q = p && p.queue;
      if (!q) return [];
      const items = Array.from(q.items || []);
      const pos = typeof q.position === 'number' ? q.position : -1;
      return items.slice(pos + 1, pos + 201).map((it, k) => {
        const at = it.attributes || {};
        const ms = (typeof it.playbackDuration === 'number' && it.playbackDuration) || at.durationInMillis || 0;
        return {
          index: pos + 1 + k,
          title: String(it.title || at.name || ''),
          artist: String(it.artistName || at.artistName || ''),
          artwork: it.artwork || at.artwork || null,
          kind: 'song',
          duration: ms / 1000,
        };
      });
    } catch (_) {
      return [];
    }
  }
  const queueKey = () => queueItems().map((i) => i.index + i.title).join('|');

  function renderUpNext() {
    const next = queueItems()[0];
    const up = $('.upnext');
    up.hidden = !next;
    if (next && up.dataset.key !== next.index + next.title) {
      up.dataset.key = next.index + next.title;
      setText('next', `${next.title}${next.artist ? ' · ' + next.artist : ''}`);
      up.querySelector('.art').replaceWith(artEl(next, 48));
    }
  }

  async function viewQueue(page, _, ctx) {
    ctx.title('Up next');
    ctx.clear();
    nowState.queueKey = queueKey();
    const items = queueItems();
    const total = items.reduce((s, i) => s + i.duration, 0);
    const p = player();
    const auto = h('button.toggle', { role: 'switch', 'aria-checked': String(!!(p && p.autoplayEnabled)) }, h('span.sw'), 'Autoplay');
    auto.addEventListener('click', () => {
      const pl = player();
      if (!pl) return;
      try {
        pl.autoplayEnabled = !pl.autoplayEnabled;
      } catch (_) {}
      auto.setAttribute('aria-checked', String(!!pl.autoplayEnabled));
      toast(pl.autoplayEnabled ? 'Autoplay on: similar music keeps playing' : 'Autoplay off');
    });
    page.append(head('Listening', 'Up next', h('button.btn.mode', { 'data-mode': 'shuffle', html: ICON.shuffle, onclick: toggleShuffle }, 'Shuffle'), h('button.btn.mode', { 'data-mode': 'repeat', html: ICON.repeat, onclick: cycleRepeat }), auto));
    page.append(h('div.sub', { text: items.length ? `${plural(items.length, 'song')} · ${fmtLong(total)}` : 'Nothing queued after this song. Use “Play next” or “Play later” on anything to add it here.' }));
    const list = h('div');
    items.forEach((it, k) => {
      const x = h('button.round-btn.x', { 'aria-label': `Remove ${it.title}`, html: ICON.x });
      x.addEventListener('click', (e) => {
        e.stopPropagation();
        try {
          const q = player().queue;
          if (typeof q.remove === 'function') q.remove(it.index);
          else throw new Error();
          setTimeout(() => showRoute(current()), 50);
        } catch (_) {
          toast('Couldn’t remove that from Up next.');
        }
      });
      const row = h('div.qrow', { role: 'button', tabindex: '0', 'aria-label': `Play ${it.title}` },
        h('span.n', { text: String(k + 1) }), artEl(it, 48),
        h('span.meta', { style: 'min-width:0;display:flex;flex-direction:column' }, h('span.t', { style: 'white-space:nowrap;overflow:hidden;text-overflow:ellipsis', text: it.title }), h('span.a', { style: 'font-size:12px;color:var(--text3);white-space:nowrap;overflow:hidden;text-overflow:ellipsis', text: it.artist })),
        h('span.d', { style: 'font-size:12px;color:var(--text3);text-align:right', text: it.duration ? fmt(it.duration) : '' }), x);
      activate(row, () => {
        try {
          const r = player().changeToMediaAtIndex(it.index);
          if (r && r.catch) r.catch(() => {});
        } catch (_) {}
      });
      list.append(row);
    });
    page.append(list);
    paintModes();
  }

  // --- Lyrics -----------------------------------------------------------------------------

  let lyricLoop = 0;
  async function viewLyrics(page, _, ctx) {
    ctx.title('Lyrics');
    page.classList.remove('page');
    page.classList.add('lyrics');
    const it = currentItem();
    if (!it) {
      ctx.clear();
      page.classList.add('static');
      page.append(emptyState('Nothing playing', 'Play a song and its lyrics show up here.'));
      return;
    }
    if (!authorized()) {
      ctx.clear();
      page.append(signInState('Lyrics come from Apple Music once you’re signed in.'));
      return;
    }
    let lyr = null;
    try {
      lyr = await cached('ly:' + it.catalogId, 3600000, () => lyricsFor(it.catalogId));
    } catch (e) {
      if (e.status !== 404) throw e;
    }
    if (!ctx.alive()) return;
    ctx.clear();
    if (!lyr || !lyr.lines.length) {
      page.classList.add('static');
      page.append(emptyState('No lyrics', `Apple Music doesn’t have lyrics for “${it.title}”.`));
      return;
    }
    page.classList.toggle('static', !lyr.synced);
    page.append(h('div.eyebrow', { text: `${it.title} · ${it.artist}` }));
    const lines = lyr.lines.map((l) => {
      const el = h('div.line', { text: l.text });
      if (lyr.synced && l.start != null) el.addEventListener('click', () => cmd('seek', l.start));
      if (l.gap) page.append(h('div.gap'));
      page.append(el);
      return el;
    });
    if (lyr.writers.length) page.append(h('div.credit', { text: 'Written by ' + lyr.writers.join(', ') }));
    if (!lyr.synced) return;
    let active = -1;
    let userScrolled = 0;
    const main = $('main');
    const onWheel = () => (userScrolled = Date.now());
    main.addEventListener('wheel', onWheel, { passive: true });
    const tickLyrics = () => {
      if (!page.isConnected) {
        main.removeEventListener('wheel', onWheel);
        return;
      }
      const p = player();
      const t = p ? Number(p.currentPlaybackTime) || 0 : 0;
      let i = -1;
      for (let k = 0; k < lyr.lines.length; k++) if (lyr.lines[k].start != null && lyr.lines[k].start <= t + 0.15) i = k;
      if (i !== active) {
        if (lines[active]) lines[active].classList.remove('on');
        active = i;
        if (lines[i]) {
          lines[i].classList.add('on');
          if (Date.now() - userScrolled > 3500) {
            const r = lines[i].getBoundingClientRect();
            const mr = main.getBoundingClientRect();
            main.scrollTo({ top: main.scrollTop + r.top - mr.top - mr.height * 0.32, behavior: 'smooth' });
          }
        }
      }
      lyricLoop = setTimeout(tickLyrics, 200);
    };
    clearTimeout(lyricLoop);
    tickLyrics();
  }
