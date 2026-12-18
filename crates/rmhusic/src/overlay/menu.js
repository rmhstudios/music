// The "…" menu on every song, album, playlist, artist and station, and the
// dialogs it opens.

  function menuAt(anchor, x, y, build) {
    const menu = h('div.menu', { role: 'menu' });
    const add = (label, icon, run, opts = {}) => {
      const b = h('button.mi', { role: 'menuitem', html: icon || '' });
      b.append(h('span', { text: label }));
      b.addEventListener('click', () => {
        closeLayer();
        Promise.resolve()
          .then(run)
          .catch((e) => toast(e && e.message ? e.message : 'That didn’t work.'));
      });
      if (opts.disabled) b.disabled = true;
      menu.append(b);
      return b;
    };
    const sep = () => {
      if (menu.lastChild && !menu.lastChild.classList.contains('sep')) menu.append(h('div.sep'));
    };
    const cap = (text) => menu.append(h('div.cap', { text }));
    build({ add, sep, cap });
    if (menu.lastChild && menu.lastChild.classList.contains('sep')) menu.lastChild.remove();
    if (anchor) anchor.setAttribute('aria-expanded', 'true');
    openLayer(menu, { onClose: () => anchor && anchor.removeAttribute('aria-expanded') });
    // Keep it on screen.
    const r = menu.getBoundingClientRect();
    const left = Math.min(x, window.innerWidth - r.width - 8);
    const top = y + r.height > window.innerHeight - 8 ? Math.max(8, y - r.height) : y;
    menu.style.left = Math.max(8, left) + 'px';
    menu.style.top = top + 'px';
    const first = menu.querySelector('.mi:not(:disabled)');
    if (first) first.focus({ preventScroll: true });
    menu.addEventListener('keydown', (e) => {
      const items = Array.from(menu.querySelectorAll('.mi:not(:disabled)'));
      const i = items.indexOf(ui.root.activeElement);
      if (e.key === 'ArrowDown') { (items[i + 1] || items[0]).focus(); e.preventDefault(); }
      else if (e.key === 'ArrowUp') { (items[i - 1] || items[items.length - 1]).focus(); e.preventDefault(); }
      else if (e.key === 'Escape') { closeLayer(); e.preventDefault(); }
      e.stopPropagation();
    });
    return menu;
  }

  // The menu for an item. `ctx` can say what the item is shown inside
  // (e.g. {playlist} to offer removing it from that playlist).
  function itemMenu(item, anchor, x, y, ctx = {}) {
    let libId = item.library ? item.id : null;
    let loved = null;
    const signed = authorized();
    const menu = menuAt(anchor, x, y, ({ add, sep, cap }) => {
      cap(item.title + (item.subtitle ? ' · ' + item.subtitle : ''));
      if (item.kind === 'curator') {
        add('Open', ICON.grid, () => openItem(item));
        return;
      }
      if (item.kind !== 'station') {
        add('Play', ICON.play, () => (item.kind === 'song' ? playSongs([item]) : playItem(item)));
        if (item.kind !== 'song' && item.kind !== 'video') add('Shuffle', ICON.shuffle, () => playItem(item, { shuffle: true }));
      } else {
        add('Play station', ICON.radio, () => playItem(item));
      }
      if (['song', 'album', 'playlist', 'video'].includes(item.kind)) {
        add('Play next', ICON.next1, () => playNext(item));
        add('Play later', ICON.later, () => playLater(item));
      }
      sep();
      if (signed && ['song', 'album', 'playlist', 'video'].includes(item.kind)) {
        const lib = add(item.library ? 'Remove from library' : 'Add to library', item.library ? ICON.trash : ICON.plus, async () => {
          if (libId) await removeFromLibrary(item, libId);
          else await addToLibrary(item);
          if (ctx.onChange) ctx.onChange();
        });
        if (!item.library) {
          inLibrary(item).then((id) => {
            if (!id || !lib.isConnected) return;
            libId = id;
            lib.innerHTML = ICON.trash;
            lib.append(h('span', { text: 'Remove from library' }));
          });
        }
        if (item.kind !== 'playlist' || !item.library) add('Add to playlist…', ICON.playlist, () => addToPlaylistDialog([item]));
      }
      if (signed && ['song', 'album', 'playlist', 'video', 'station'].includes(item.kind)) {
        const love = add('Love', ICON.heart, async () => {
          await setRating(item, loved === 1 ? 0 : 1);
          if (ctx.onChange) ctx.onChange();
        });
        ratingOf(item).then((v) => {
          loved = v;
          if (!love.isConnected) return;
          love.innerHTML = v === 1 ? ICON.heartOn : ICON.heart;
          love.append(h('span', { text: v === 1 ? 'Remove love' : 'Love' }));
        });
        if (item.kind === 'song' || item.kind === 'album') add('Suggest less like this', ICON.dislike, () => setRating(item, -1));
      }
      sep();
      if (item.kind === 'song' || item.kind === 'video') {
        if (!ctx.inAlbum) add('Go to album', ICON.album, async () => {
          const a = await related(item, 'albums');
          if (a) openItem(a);
          else toast('Couldn’t find the album.');
        });
        add('Go to artist', ICON.artist, async () => {
          const a = await related(item, 'artists');
          if (a) openItem(a);
          else toast('Couldn’t find the artist.');
        });
      } else if (item.kind === 'album' && !ctx.inArtist) {
        add('Go to artist', ICON.artist, async () => {
          const a = await related(item, 'artists');
          if (a) openItem(a);
          else toast('Couldn’t find the artist.');
        });
      }
      if (item.kind !== 'station' && (item.catalogId || !item.library)) add('Start station', ICON.radio, () => startStation(item));
      sep();
      if (item.url) {
        add('Copy link', ICON.link, async () => {
          await navigator.clipboard.writeText(item.url);
          toast('Link copied');
        });
        add('Show in Apple view', ICON.apple, () => appleView(item.url));
      }
    });
    return menu;
  }

  // A "…" button for an item.
  function moreButton(item, ctx) {
    const b = h('button.round-btn.mo', { 'aria-label': `More for ${item.title}`, 'aria-haspopup': 'menu', html: ICON.more });
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      const r = b.getBoundingClientRect();
      itemMenu(item, b, r.right - 220, r.bottom + 4, ctx);
    });
    return b;
  }

  // Right-click anywhere on an item opens its menu.
  function withMenu(el, item, ctx) {
    el.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      e.stopPropagation();
      itemMenu(item, null, e.clientX, e.clientY, ctx);
    });
    return el;
  }

  // --- Dialogs ----------------------------------------------------------------------

  function dialog(title, sub, body, actions) {
    const d = h('div.dialog', { role: 'dialog', 'aria-label': title },
      h('header', null, h('div.h2', { text: title }), sub ? h('div.sub', { text: sub }) : null),
      body,
      actions && actions.length ? h('footer', null, actions) : null);
    d.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { closeLayer(); e.preventDefault(); }
      e.stopPropagation();
    });
    openLayer(d, { scrim: true });
    return d;
  }

  async function addToPlaylistDialog(items) {
    const body = h('div.body', null, h('div.more-loading', { text: 'Loading your playlists…' }));
    const what = items.length === 1 ? `“${items[0].title}”` : plural(items.length, 'item');
    dialog('Add to playlist', `Add ${what} to one of your playlists.`, body, [
      h('button.btn', { text: 'Cancel', onclick: closeLayer }),
      h('button.btn.primary', { html: ICON.plus, onclick: () => newPlaylistDialog(items) }, 'New playlist'),
    ]);
    try {
      const lists = (await libraryPlaylists()).filter((p) => p.raw.attributes && p.raw.attributes.canEdit !== false);
      body.textContent = '';
      if (!lists.length) body.append(h('div.more-loading', { text: 'You have no playlists you can add to yet.' }));
      for (const pl of lists) {
        body.append(h('button.opt', {
          onclick: async () => {
            closeLayer();
            try {
              await addToPlaylist(pl, items);
            } catch (e) {
              toast(`Couldn’t add to “${pl.title}”: ${e.message}`);
            }
          },
        }, artEl(pl, 40), h('span', { text: pl.title })));
      }
    } catch (e) {
      body.textContent = '';
      body.append(h('div.more-loading', { text: e.message }));
    }
  }

  function newPlaylistDialog(items) {
    if (!authorized()) {
      toast('Sign in to Apple Music to make playlists.');
      return;
    }
    const name = h('input', { type: 'text', maxlength: '120', placeholder: 'Untitled playlist', 'aria-label': 'Name' });
    const desc = h('input', { type: 'text', maxlength: '400', placeholder: 'Optional', 'aria-label': 'Description' });
    const make = async () => {
      const n = name.value.trim() || 'Untitled playlist';
      closeLayer();
      try {
        const pl = await createPlaylist(n, desc.value.trim(), items);
        if (pl) go('playlist', { id: pl.id, library: true });
      } catch (e) {
        toast(`Couldn’t make the playlist: ${e.message}`);
      }
    };
    name.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') make();
    });
    const what = items && items.length ? (items.length === 1 ? `With “${items[0].title}”.` : `With ${plural(items.length, 'item')}.`) : '';
    dialog('New playlist', what, h('div.body', null, h('label.field', null, 'Name', name), h('label.field', null, 'Description', desc)), [
      h('button.btn', { text: 'Cancel', onclick: closeLayer }),
      h('button.btn.primary', { text: 'Create', onclick: make }),
    ]);
    name.focus();
  }
