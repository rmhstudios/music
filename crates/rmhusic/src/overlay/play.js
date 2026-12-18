// Playing things: hands the page's player a queue, the way Apple's own page
// does when you press Play.

  const quiet = (x) => (x && typeof x.then === 'function' ? x : Promise.resolve(x));

  function queueDescriptor(item) {
    const id = item.id;
    switch (item.kind) {
      case 'album': return { album: id };
      case 'playlist': return { playlist: id };
      case 'station': return { station: id };
      case 'video': return { musicVideo: id };
      default: return { song: id };
    }
  }

  async function withPlayer(what, f) {
    try {
      const p = await ready();
      if (!authorized()) {
        toast('Sign in to Apple Music to play.');
        signIn();
        return;
      }
      await f(p);
      setTimeout(tick, 400);
    } catch (e) {
      toast(`Couldn’t ${what}${e && e.message ? ': ' + e.message : '.'}`);
    }
  }

  // Play an album, playlist, station, artist (its top songs) or song.
  function playItem(item, { shuffle = false, startWith } = {}) {
    if (item.kind === 'artist') return playArtist(item, shuffle);
    if (item.kind === 'curator') return go('curator', { id: item.id, type: item.type });
    if (item.kind === 'video') {
      toast('Music videos play in Apple view.');
    }
    return withPlayer('play that', async (p) => {
      p.shuffleMode = shuffle ? 1 : 0;
      const desc = Object.assign(queueDescriptor(item), { startPlaying: true });
      if (typeof startWith === 'number' && !shuffle) desc.startWith = startWith;
      await quiet(p.setQueue(desc));
      if (item.kind === 'video') appleView();
    });
  }

  // Play a list of songs (from a library list, search results, a shelf),
  // starting at `index`. Long lists are trimmed around the start.
  function playSongs(items, index = 0, { shuffle = false } = {}) {
    const songs = items.filter((s) => s && (s.kind === 'song' || s.kind === 'video'));
    if (!songs.length) return;
    const at = Math.max(0, songs.indexOf(items[index]));
    const from = Math.max(0, at - 100);
    const slice = songs.slice(from, from + 400);
    return withPlayer('play that', async (p) => {
      p.shuffleMode = shuffle ? 1 : 0;
      const desc = { songs: slice.map((s) => s.id), startPlaying: true };
      if (!shuffle) desc.startWith = at - from;
      await quiet(p.setQueue(desc));
    });
  }

  async function playArtist(artist, shuffle) {
    try {
      const id = artist.library ? artist.catalogId : artist.id;
      if (!id) throw new Error('no catalog artist');
      const r = await call(`/v1/catalog/${sf()}/artists/${encodeURIComponent(id)}/view/top-songs`, { limit: 30 });
      playSongs(norms(r.data), 0, { shuffle });
    } catch (_) {
      toast('Couldn’t find songs to play for this artist.');
    }
  }

  function playNext(item) {
    return withPlayer('add that', async (p) => {
      await quiet(p.playNext(queueDescriptor(item)));
      toast(`“${item.title}” plays next`);
    });
  }
  function playLater(item) {
    return withPlayer('add that', async (p) => {
      await quiet(p.playLater(queueDescriptor(item)));
      toast(`“${item.title}” added to Up next`);
    });
  }

  function startStation(item) {
    return withPlayer('start a station', async (p) => {
      const id = item.library ? item.catalogId : item.id;
      if (!id) throw new Error('this isn’t in the Apple Music catalog');
      const key = item.kind === 'artist' ? 'artist' : item.kind === 'album' ? 'album' : item.kind === 'playlist' ? 'playlist' : 'song';
      await quiet(p.setStationQueue({ [key]: id }));
      toast(`Playing a station based on “${item.title}”`);
    });
  }

  const shuffleOn = () => {
    const p = player();
    return !!(p && p.shuffleMode);
  };
  const repeatMode = () => {
    const p = player();
    return (p && p.repeatMode) || 0; // 0 off, 1 one, 2 all
  };
  function toggleShuffle() {
    const p = player();
    if (!p) return;
    try {
      p.shuffleMode = p.shuffleMode ? 0 : 1;
    } catch (_) {}
    paintModes();
  }
  function cycleRepeat() {
    const p = player();
    if (!p) return;
    try {
      p.repeatMode = { 0: 2, 2: 1, 1: 0 }[p.repeatMode || 0];
    } catch (_) {}
    paintModes();
  }
  function setVolume(v) {
    const p = player();
    if (!p) return;
    try {
      p.volume = Math.min(1, Math.max(0, v));
      if (v > 0 && p.isMuted && typeof p.unmute === 'function') p.unmute();
    } catch (_) {}
    paintModes();
  }
  const volume = () => {
    const p = player();
    return p && typeof p.volume === 'number' ? p.volume : 1;
  };
