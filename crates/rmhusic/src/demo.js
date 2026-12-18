// A pretend player for debug builds (RMHUSIC_DEMO=1): invented songs, no
// audio. Lets the interface be worked on without an Apple Music account.
(() => {
  const songs = [
    ['Harbour Lights', 'Halden Vey', 'Slow Weather', 222],
    ['Paper Lanterns', 'Mora Lune', 'Paper Lanterns', 198],
    ['Thin Air', 'Northbound Tape', 'Glasshouse', 245],
    ['Low Tide', 'Saffi Okoro', 'Low Tide Radio', 238],
    ['Lamplighter', 'Teodor Ash', 'Small Hours', 216],
    ['Wide Fields', 'Corin Bay', 'Wide Fields', 256],
  ].map(([title, artistName, albumName, secs], i) => ({
    id: 'demo' + i, title, artistName, albumName, playbackDuration: secs * 1000,
  }));
  let index = 0;
  let playing = true;
  let pos = 84;
  let at = Date.now();
  const now = () => (playing ? pos + (Date.now() - at) / 1000 : pos);
  const p = {
    isAuthorized: true,
    get isPlaying() { return playing; },
    get nowPlayingItem() { return songs[index]; },
    get currentPlaybackTime() { return Math.min(now(), songs[index].playbackDuration / 1000); },
    queue: { get items() { return songs; }, get position() { return index; } },
    play() { pos = now(); at = Date.now(); playing = true; },
    pause() { pos = now(); playing = false; },
    stop() { p.pause(); },
    skipToNextItem() { index = (index + 1) % songs.length; pos = 0; at = Date.now(); },
    skipToPreviousItem() { index = (index + songs.length - 1) % songs.length; pos = 0; at = Date.now(); },
    seekToTime(t) { pos = t; at = Date.now(); },
    changeToMediaAtIndex(i) { index = i; pos = 0; at = Date.now(); },
  };
  window.__rmhusicDemo = p;
})();
