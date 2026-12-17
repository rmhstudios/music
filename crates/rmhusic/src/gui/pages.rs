//! Drawing: panels, pages, song tables, dialogs.

use eframe::egui::{self, vec2, Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use std::sync::Arc;
use std::time::Instant;

use super::theme::{self, ACCENT, LOSSLESS};
use super::widgets::{self, Icon};
use super::{Action, App, CatalogKind, CatalogPage, Dialog, Page, SearchScope, SettingsDraft};
use crate::player::{Backend, PlayState, PlayerCmd};
use crate::queue::Repeat;
use crate::store::{AlbumRow, LocalFile, PlaylistRow, SongRow};
use crate::util::{fmt_ms, fmt_secs, fmt_total, year};

/// How a song table should look.
#[derive(Clone, Copy, PartialEq)]
pub enum TableKind {
    /// Library or catalog list: artwork, title, artist, album.
    Full,
    /// An album's tracks: track numbers, no album column.
    Album,
    /// A playlist: artwork, title, artist, album.
    Playlist,
}

/// Text and artwork for an album/playlist page header.
struct Header<'a> {
    art: Option<&'a str>,
    fallback: Icon,
    kind: &'a str,
    title: &'a str,
    sub: &'a str,
    meta: &'a str,
}

impl App {
    pub(crate) fn draw(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        let full = ui.max_rect();
        self.ambient.paint(ui, full);
        let gap = theme::space::M as i8;

        egui::Panel::bottom("player")
            .show_separator_line(false)
            .exact_size(96.0)
            .frame(theme::glass_frame(
                &pal,
                20,
                Margin {
                    left: gap,
                    right: gap,
                    top: 0,
                    bottom: gap,
                },
                Margin::symmetric(16, 12),
            ))
            .show(ui, |ui| self.player_bar(ui));

        egui::Panel::left("sidebar")
            .show_separator_line(false)
            .resizable(true)
            .default_size(240.0)
            .size_range(200.0..=330.0)
            .frame(theme::glass_frame(
                &pal,
                18,
                Margin {
                    left: gap,
                    right: 0,
                    top: gap,
                    bottom: gap,
                },
                Margin::same(12),
            ))
            .show(ui, |ui| self.sidebar(ui));

        // Up Next slides in and out.
        let mut queue_open = self.show_queue;
        {
            egui::Panel::right("queue")
                .show_separator_line(false)
                .resizable(true)
                .default_size(310.0)
                .size_range(250.0..=430.0)
                .frame(theme::glass_frame(
                    &pal,
                    18,
                    Margin {
                        left: 0,
                        right: gap,
                        top: gap,
                        bottom: gap,
                    },
                    Margin::same(12),
                ))
                .show_collapsible(ui, &mut queue_open, |ui| self.queue_panel(ui));
        }

        let central = egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.wash)
                    .corner_radius(CornerRadius::same(18))
                    .stroke(egui::Stroke::new(1.0, pal.glass_stroke))
                    .outer_margin(Margin::same(gap))
                    .inner_margin(Margin {
                        left: 32,
                        right: 24,
                        top: 24,
                        bottom: 8,
                    }),
            )
            .show(ui, |ui| self.content(ui));
        // Corner controls sit inside the content surface, whatever panels are open.
        self.content_rect = central.response.rect.shrink(f32::from(gap));

        self.dialogs(ui.ctx());
        self.draw_toasts(ui.ctx());
    }

    // ------------------------------------------------------------------
    // Sidebar
    // ------------------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        ui.horizontal(|ui| {
            ui.add_space(theme::space::S);
            let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(6), ACCENT);
            widgets::paint_icon(ui.painter(), r.shrink(5.0), Icon::Note, Color32::WHITE);
            ui.label(
                RichText::new("rMhusic")
                    .size(19.0)
                    .family(theme::display())
                    .color(pal.strong),
            );
        });
        ui.add_space(theme::space::M);

        // Search field
        let search = egui::TextEdit::singleline(&mut self.search_text)
            .hint_text("Search")
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(10, 6));
        let resp = ui.add(search);
        if std::mem::take(&mut self.focus_search) {
            resp.request_focus();
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.actions.push(Action::Search(self.search_text.clone()));
        }

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let page = self.page().clone();
                let mut nav = |ui: &mut Ui, icon, label: &str, target: Page| {
                    let selected = std::mem::discriminant(&page) == std::mem::discriminant(&target);
                    if widgets::nav_item(ui, icon, label, selected).clicked() {
                        self.actions.push(Action::Navigate(target));
                    }
                };
                widgets::sidebar_heading(ui, "Apple Music");
                nav(ui, Icon::Home, "Home", Page::Home);
                nav(ui, Icon::Search, "Search", Page::Search);
                nav(ui, Icon::Clock, "Recently Played", Page::Recent);

                widgets::sidebar_heading(ui, "Library");
                nav(ui, Icon::Clock, "Recently Added", Page::RecentlyAdded);
                nav(ui, Icon::Person, "Artists", Page::Artists);
                nav(ui, Icon::Album, "Albums", Page::Albums);
                nav(ui, Icon::Note, "Songs", Page::Songs);
                nav(ui, Icon::Disc, "Lossless Files", Page::Local);

                ui.add_space(theme::space::L);
                ui.horizontal(|ui| {
                    ui.add_space(theme::space::S);
                    ui.label(RichText::new("Playlists").size(11.5).color(pal.faint));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Plus, 11.0, pal.muted, "New Playlist")
                            .clicked()
                        {
                            self.actions.push(Action::NewPlaylist(vec![]));
                        }
                    });
                });
                let playlists = self.lib.playlists.clone();
                for p in playlists.iter() {
                    let selected = matches!(&page, Page::Playlist(cur) if cur.id == p.id);
                    let label = if p.is_pending() {
                        format!("{} (saving…)", p.name)
                    } else {
                        p.name.clone()
                    };
                    let r = widgets::playlist_item(ui, p.artwork_url.as_deref(), &label, selected);
                    if r.clicked() {
                        self.actions
                            .push(Action::Navigate(Page::Playlist(p.clone())));
                    }
                }
                if playlists.is_empty() {
                    ui.label(RichText::new("No playlists yet").small().color(pal.faint));
                }
            });
    }

    // ------------------------------------------------------------------
    // Bottom bar
    // ------------------------------------------------------------------

    fn player_bar(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        let st = self.status.clone();
        let w = ui.available_width();
        let side = (w * 0.3).clamp(220.0, 380.0);
        ui.horizontal_centered(|ui| {
            // Now playing
            ui.allocate_ui_with_layout(
                vec2(side, 64.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(side);
                    if let Some(item) = &st.current {
                        let art = item.song.artwork_url.as_deref();
                        if widgets::artwork(ui, art, 56.0, 6, Icon::Note).clicked()
                            && !item.song.id.starts_with("file:")
                        {
                            self.actions.push(Action::GoToAlbumOf(item.song.clone()));
                        }
                        ui.vertical(|ui| {
                            ui.add_space(theme::space::S);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&item.song.name)
                                        .family(theme::semibold())
                                        .color(pal.strong),
                                )
                                .truncate(),
                            );
                            let artist = ui.add(
                                egui::Label::new(RichText::new(&item.song.artist).color(pal.muted))
                                    .truncate()
                                    .sense(Sense::click()),
                            );
                            if artist.clicked() {
                                self.actions
                                    .push(Action::GoToArtist(item.song.artist.clone()));
                            }
                            let quality = st.quality_label();
                            let color = match st.backend {
                                Some(Backend::Local) if quality.contains("lossless") => LOSSLESS,
                                Some(Backend::Preview) => Color32::from_rgb(230, 170, 60),
                                _ => pal.faint,
                            };
                            ui.label(RichText::new(quality).small().color(color));
                        });
                    } else {
                        widgets::artwork(ui, None, 56.0, 6, Icon::Note);
                        ui.label(RichText::new("Not playing").color(pal.faint));
                    }
                },
            );

            // Transport + progress
            let mid = (ui.available_width() - side).max(240.0);
            ui.allocate_ui_with_layout(vec2(mid, 64.0), Layout::top_down(Align::Center), |ui| {
                ui.horizontal(|ui| {
                    let controls_w = 5.0 * 34.0 + 40.0;
                    ui.add_space(((mid - controls_w) / 2.0).max(0.0));
                    let shuffle_c = if st.shuffle { ACCENT } else { pal.muted };
                    if widgets::icon_button(ui, Icon::Shuffle, 15.0, shuffle_c, "Shuffle").clicked()
                    {
                        self.actions.push(Action::Player(PlayerCmd::ToggleShuffle));
                    }
                    if widgets::icon_button(ui, Icon::Prev, 16.0, pal.strong, "Previous").clicked()
                    {
                        self.actions.push(Action::Player(PlayerCmd::Prev));
                    }
                    let playing = matches!(st.state, PlayState::Playing | PlayState::Loading);
                    if widgets::play_button(ui, playing, 38.0).clicked() {
                        self.actions.push(Action::Player(PlayerCmd::Toggle));
                    }
                    if widgets::icon_button(ui, Icon::Next, 16.0, pal.strong, "Next").clicked() {
                        self.actions.push(Action::Player(PlayerCmd::Next));
                    }
                    let (icon, c) = match st.repeat {
                        Repeat::Off => (Icon::Repeat, pal.muted),
                        Repeat::All => (Icon::Repeat, ACCENT),
                        Repeat::One => (Icon::RepeatOne, ACCENT),
                    };
                    if widgets::icon_button(ui, icon, 15.0, c, "Repeat").clicked() {
                        self.actions.push(Action::Player(PlayerCmd::CycleRepeat));
                    }
                });
                ui.horizontal(|ui| {
                    let bar_w = (mid - 110.0).min(560.0);
                    ui.add_space(((mid - bar_w - 96.0) / 2.0).max(0.0));
                    // Nothing to time while idle: keep the layout, hide the numbers.
                    let time_color = if st.current.is_some() {
                        pal.faint
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.label(
                        RichText::new(fmt_secs(st.position))
                            .small()
                            .color(time_color),
                    );
                    let frac = if st.duration > 0.0 {
                        (st.position / st.duration) as f32
                    } else {
                        0.0
                    };
                    if let Some(f) = widgets::seek_bar(ui, frac, bar_w) {
                        if st.duration > 0.0 {
                            self.actions
                                .push(Action::Player(PlayerCmd::SeekTo(f as f64 * st.duration)));
                        }
                    }
                    ui.label(
                        RichText::new(fmt_secs(st.duration))
                            .small()
                            .color(time_color),
                    );
                });
            });

            // Right: rating, volume, queue
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let qc = if self.show_queue { ACCENT } else { pal.muted };
                if widgets::icon_button(ui, Icon::Queue, 15.0, qc, "Up Next").clicked() {
                    self.show_queue = !self.show_queue;
                }
                let mut vol = st.volume;
                ui.spacing_mut().slider_width = 90.0;
                if ui
                    .add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false))
                    .changed()
                {
                    self.actions.push(Action::Player(PlayerCmd::SetVolume(vol)));
                }
                widgets::icon_button(ui, Icon::Volume, 14.0, pal.muted, "");
                if let Some(item) = &st.current {
                    if !item.song.id.starts_with("file:") {
                        let loved = self.ratings.get(&item.song.id) == Some(&1);
                        let icon = if loved {
                            Icon::HeartFilled
                        } else {
                            Icon::Heart
                        };
                        if widgets::icon_button(
                            ui,
                            icon,
                            15.0,
                            if loved { ACCENT } else { pal.muted },
                            "Love",
                        )
                        .clicked()
                        {
                            self.actions.push(Action::Rate(item.song.clone(), 1));
                        }
                    }
                }
                if st.bridge.connected {
                    let (txt, c) = if st.bridge.authorized {
                        ("● streaming", LOSSLESS)
                    } else {
                        ("● sign in", Color32::from_rgb(230, 170, 60))
                    };
                    ui.label(RichText::new(txt).small().color(c))
                        .on_hover_text("The player is connected");
                }
            });
        });
    }

    // ------------------------------------------------------------------
    // Up Next
    // ------------------------------------------------------------------

    fn queue_panel(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Up Next")
                    .size(17.0)
                    .family(theme::semibold())
                    .color(pal.strong),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.status.queue.is_empty() && ui.small_button("Clear").clicked() {
                    self.actions.push(Action::Player(PlayerCmd::Stop));
                }
            });
        });
        ui.add_space(theme::space::S);
        let queue = self.status.queue.clone();
        let cur = self.status.queue_index;
        if queue.is_empty() {
            ui.label(
                RichText::new("Nothing queued. Right-click a song and choose “Play Next”.")
                    .color(pal.faint),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, 48.0, queue.len(), |ui, range| {
                for i in range {
                    let item = &queue[i];
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
                    let is_cur = Some(i) == cur;
                    if is_cur {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(8), pal.selected);
                    } else if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(8), pal.hover);
                    }
                    let art =
                        egui::Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(36.0, 36.0));
                    widgets::paint_artwork(
                        ui,
                        art,
                        item.song.artwork_url.as_deref(),
                        4,
                        Icon::Note,
                    );
                    let past = cur.is_some_and(|c| i < c);
                    let tc = if is_cur {
                        ACCENT
                    } else if past {
                        pal.faint
                    } else {
                        pal.strong
                    };
                    let text_w = rect.width() - 56.0;
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        item.song.name.clone(),
                        egui::FontId::proportional(13.5),
                        tc,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
                    ui.painter().galley(
                        rect.min + vec2(50.0, 8.0),
                        ui.painter().layout_job(job),
                        tc,
                    );
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        item.song.artist.clone(),
                        egui::FontId::proportional(12.0),
                        pal.muted,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
                    ui.painter().galley(
                        rect.min + vec2(50.0, 26.0),
                        ui.painter().layout_job(job),
                        pal.muted,
                    );
                    if resp.double_clicked() || (resp.clicked() && !is_cur) {
                        self.actions.push(Action::Player(PlayerCmd::Jump(i)));
                    }
                }
            });
    }

    // ------------------------------------------------------------------
    // Pages
    // ------------------------------------------------------------------

    fn content(&mut self, ui: &mut Ui) {
        // A new page fades in and rises into place.
        if self.shown_page.as_ref() != Some(self.page()) {
            self.shown_page = Some(self.page().clone());
            self.page_changed_at = Instant::now();
        }
        let t = theme::ease_out(self.page_changed_at.elapsed().as_secs_f32() / theme::SMOOTH);
        if t < 1.0 {
            ui.multiply_opacity(t);
            ui.add_space(10.0 * (1.0 - t));
            ui.ctx().request_repaint();
        }
        if self.history.len() > 1 {
            let pal = theme::palette(ui);
            ui.horizontal(|ui| {
                if widgets::icon_button(ui, Icon::Back, 14.0, pal.muted, "Back (Esc)").clicked() {
                    self.actions.push(Action::Back);
                }
            });
        }
        if !self.has_credentials() && matches!(self.page(), Page::Home) {
            return self.setup_page(ui);
        }
        match self.page().clone() {
            Page::Home => self.home(ui),
            Page::Search => self.search_page(ui),
            Page::Recent => {
                self.header(ui, "Recently Played", None);
                match self.recent.clone() {
                    Some(songs) => self.song_list(ui, "recent", &songs, TableKind::Full, false),
                    None if self.signed_in() => {
                        ui.spinner();
                    }
                    None => {
                        self.empty(ui, "Sign in to see what you've played on all your devices.")
                    }
                }
            }
            Page::RecentlyAdded => {
                self.header(ui, "Recently Added", None);
                let mut albums: Vec<AlbumRow> = self.lib.albums.iter().cloned().collect();
                albums.sort_by(|a, b| b.date_added.cmp(&a.date_added));
                albums.truncate(120);
                self.album_grid(ui, &albums, true);
            }
            Page::Songs => {
                let songs = self.lib.songs.clone();
                self.header(ui, "Songs", Some(songs.len()));
                self.song_list(ui, "songs", &songs, TableKind::Full, true);
            }
            Page::Albums => {
                let albums = self.lib.albums.clone();
                self.header(ui, "Albums", Some(albums.len()));
                let f = self.filter.to_lowercase();
                let shown: Vec<AlbumRow> = albums
                    .iter()
                    .filter(|a| {
                        f.is_empty()
                            || a.name.to_lowercase().contains(&f)
                            || a.artist.to_lowercase().contains(&f)
                    })
                    .cloned()
                    .collect();
                self.album_grid(ui, &shown, false);
            }
            Page::Artists => self.artists_page(ui),
            Page::Local => self.local_page(ui),
            Page::Playlist(p) => self.playlist_page(ui, &p),
            Page::Album(a) => self.album_page(ui, &a),
            Page::Artist(a) => {
                let songs = self.page_songs.clone();
                let albums: Vec<AlbumRow> = self
                    .lib
                    .albums
                    .iter()
                    .filter(|al| al.artist == a.name || al.artist.contains(&a.name))
                    .cloned()
                    .collect();
                self.header(ui, &a.name, None);
                ui.horizontal(|ui| {
                    if widgets::pill_button(ui, Some(Icon::Play), "Play", true).clicked() {
                        self.actions.push(Action::Play {
                            order: (0..songs.len()).collect(),
                            songs: songs.clone(),
                            start: 0,
                            shuffle: false,
                        });
                    }
                    if widgets::pill_button(ui, Some(Icon::Shuffle), "Shuffle", false).clicked() {
                        self.actions.push(Action::Play {
                            order: (0..songs.len()).collect(),
                            songs: songs.clone(),
                            start: 0,
                            shuffle: true,
                        });
                    }
                });
                ui.add_space(theme::space::S);
                egui::ScrollArea::vertical()
                    .id_salt("artist")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !albums.is_empty() {
                            widgets::section_title(ui, "Albums");
                            self.tile_row(ui, &albums);
                        }
                        widgets::section_title(ui, "Songs");
                        self.song_table(
                            ui,
                            "artist-songs",
                            &songs,
                            &(0..songs.len()).collect::<Vec<_>>(),
                            TableKind::Full,
                            false,
                        );
                    });
            }
            Page::Catalog(c) => self.catalog_page(ui, &c),
        }
    }

    fn header(&mut self, ui: &mut Ui, title: &str, count: Option<usize>) {
        let pal = theme::palette(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(title)
                    .size(32.0)
                    .family(theme::display())
                    .color(pal.strong),
            );
            if let Some(n) = count {
                ui.label(RichText::new(n.to_string()).size(15.0).color(pal.faint));
            }
            let filterable = matches!(
                self.page(),
                Page::Songs | Page::Albums | Page::Artists | Page::Local | Page::Playlist(_)
            );
            if filterable {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Filter")
                            .desired_width(200.0),
                    );
                });
            }
        });
        ui.add_space(theme::space::L);
    }

    fn empty(&self, ui: &mut Ui, msg: &str) {
        let pal = theme::palette(ui);
        ui.add_space(theme::space::XXXL);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(msg).size(15.0).color(pal.faint));
        });
    }

    fn setup_page(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(theme::space::XXL);
            ui.vertical_centered(|ui| {
                ui.set_max_width(520.0);
                let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(18), ACCENT);
                widgets::paint_icon(ui.painter(), r.shrink(20.0), Icon::Note, Color32::WHITE);
                ui.add_space(theme::space::M);
                ui.label(RichText::new("Welcome to rMhusic").size(30.0).family(theme::display()).color(pal.strong));
                ui.label(RichText::new("Connect rMhusic to Apple Music once, then sign in with your Apple ID.").color(pal.muted));
                ui.add_space(theme::space::L);
            });
            egui::Frame::new().fill(pal.glass).stroke(egui::Stroke::new(1.0, pal.glass_stroke)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(20)).show(ui, |ui| {
                ui.set_max_width(520.0);
                ui.label(RichText::new("Apple Music access").family(theme::semibold()).color(pal.strong));
                ui.label(
                    RichText::new(
                        "Apple requires third-party players to use a MusicKit key from an Apple Developer account. \
                         Create one under Certificates, Identifiers & Profiles → Keys (enable Media Services), \
                         download the .p8 file, and enter its details here.",
                    )
                    .small()
                    .color(pal.muted),
                );
                ui.add_space(theme::space::M);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.setup.use_token, false, "MusicKit key");
                    ui.selectable_value(&mut self.setup.use_token, true, "Developer token");
                });
                ui.add_space(theme::space::S);
                egui::Grid::new("setup").num_columns(2).spacing(vec2(10.0, 8.0)).show(ui, |ui| {
                    if self.setup.use_token {
                        ui.label("Token");
                        ui.add(egui::TextEdit::singleline(&mut self.setup.token).desired_width(340.0).password(true));
                        ui.end_row();
                    } else {
                        ui.label("Team ID");
                        ui.add(egui::TextEdit::singleline(&mut self.setup.team_id).hint_text("ABCDE12345").desired_width(340.0));
                        ui.end_row();
                        ui.label("Key ID");
                        ui.add(egui::TextEdit::singleline(&mut self.setup.key_id).hint_text("XYZ9876543").desired_width(340.0));
                        ui.end_row();
                        ui.label("Key file");
                        ui.add(egui::TextEdit::singleline(&mut self.setup.key_path).hint_text("/path/to/AuthKey_XYZ9876543.p8").desired_width(340.0));
                        ui.end_row();
                    }
                });
                if let Some(e) = &self.setup.error {
                    ui.colored_label(Color32::from_rgb(230, 80, 80), e);
                }
                ui.add_space(theme::space::M);
                ui.horizontal(|ui| {
                    if widgets::pill_button(ui, None, "Continue", true).clicked() {
                        self.save_setup();
                    }
                    if widgets::pill_button(ui, None, "Use local files only", false).clicked() {
                        self.actions.push(Action::Navigate(Page::Local));
                    }
                });
            });
        });
    }

    fn home(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        ui.label(
            RichText::new("Home")
                .size(32.0)
                .family(theme::display())
                .color(pal.strong),
        );
        ui.add_space(theme::space::S);
        egui::ScrollArea::vertical().id_salt("home").auto_shrink([false, false]).show(ui, |ui| {
            if !self.signed_in() {
                egui::Frame::new().fill(pal.glass).stroke(egui::Stroke::new(1.0, pal.glass_stroke)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(20)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Sign in to Apple Music").size(19.0).family(theme::semibold()).color(pal.strong));
                    let how = if self.uses_player_window() {
                        "Sign-in happens on Apple's own page in rMhusic's player window; rMhusic never sees your password. \
                         Keep that window open afterwards (minimized is fine): it streams full tracks."
                    } else {
                        "Sign-in happens on Apple's own page in your browser; rMhusic never sees your password. \
                         Keep that browser tab open afterwards: it streams full tracks for rMhusic."
                    };
                    ui.label(RichText::new(how).color(pal.muted));
                    ui.add_space(theme::space::S);
                    if widgets::pill_button(ui, None, "Sign In", true).clicked() {
                        self.actions.push(Action::SignIn);
                    }
                });
                ui.add_space(theme::space::L);
            } else if !self.status.bridge.is_ready() {
                egui::Frame::new().fill(pal.glass).stroke(egui::Stroke::new(1.0, pal.glass_stroke)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Open the player to stream full tracks (otherwise you'll hear 30-second previews).").color(pal.muted));
                        if ui.button("Open player").clicked() {
                            self.actions.push(Action::SignIn);
                        }
                    });
                });
                ui.add_space(theme::space::M);
            }

            if let Some(recent) = self.recent.clone() {
                if !recent.is_empty() {
                    widgets::section_title(ui, "Recently Played");
                    self.song_tiles(ui, &recent);
                }
            }
            let mut added: Vec<AlbumRow> = self.lib.albums.iter().cloned().collect();
            if !added.is_empty() {
                added.sort_by(|a, b| b.date_added.cmp(&a.date_added));
                added.truncate(12);
                widgets::section_title(ui, "Recently Added");
                self.tile_row(ui, &added);
            }
            let playlists: Vec<PlaylistRow> = self.lib.playlists.iter().take(12).cloned().collect();
            if !playlists.is_empty() {
                widgets::section_title(ui, "Your Playlists");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(18.0, 14.0);
                    for p in &playlists {
                        let r = widgets::tile(ui, p.artwork_url.as_deref(), 160.0, &p.name, "Playlist", Icon::List);
                        if r.clicked() {
                            self.actions.push(Action::Navigate(Page::Playlist(p.clone())));
                        }
                    }
                });
            }
            let lossless = self.lib.local.iter().filter(|f| f.lossless).count();
            if lossless > 0 {
                ui.add_space(theme::space::L);
                ui.label(RichText::new(format!("{lossless} lossless files of your own, {} matched to your library", self.matches.len())).small().color(pal.faint));
            }
            if self.signed_in() && self.lib.songs.is_empty() && self.syncing.is_some() {
                ui.add_space(theme::space::XXL);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading your library…");
                });
            }
            ui.add_space(theme::space::XL);
        });
    }

    /// Horizontal strip of song tiles (Recently Played on Home).
    fn song_tiles(&mut self, ui: &mut Ui, songs: &Arc<Vec<SongRow>>) {
        egui::ScrollArea::horizontal()
            .id_salt("recent-strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    for (i, s) in songs.iter().enumerate().take(20) {
                        let r = widgets::tile(
                            ui,
                            s.artwork_url.as_deref(),
                            150.0,
                            &s.name,
                            &s.artist,
                            Icon::Note,
                        );
                        if r.clicked() {
                            self.actions.push(Action::Play {
                                songs: songs.clone(),
                                order: (0..songs.len()).collect(),
                                start: i,
                                shuffle: false,
                            });
                        }
                        r.context_menu(|ui| self.song_menu(ui, s, &[]));
                    }
                });
            });
    }

    fn tile_row(&mut self, ui: &mut Ui, albums: &[AlbumRow]) {
        egui::ScrollArea::horizontal()
            .id_salt(ui.next_auto_id())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    for a in albums {
                        self.album_tile(ui, a, 160.0);
                    }
                });
            });
    }

    fn album_tile(&mut self, ui: &mut Ui, a: &AlbumRow, w: f32) {
        let r = widgets::tile(
            ui,
            a.artwork_url.as_deref(),
            w,
            &a.name,
            &a.artist,
            Icon::Album,
        );
        if widgets::tile_play_clicked(&r, w) {
            let songs = Arc::new(self.c.store.album_songs(a).unwrap_or_default());
            self.actions.push(Action::Play {
                order: (0..songs.len()).collect(),
                songs,
                start: 0,
                shuffle: false,
            });
        } else if r.clicked() {
            self.actions.push(Action::Navigate(Page::Album(a.clone())));
        }
        r.context_menu(|ui| {
            if ui.button("Play").clicked() {
                let songs = Arc::new(self.c.store.album_songs(a).unwrap_or_default());
                self.actions.push(Action::Play {
                    order: (0..songs.len()).collect(),
                    songs,
                    start: 0,
                    shuffle: false,
                });
            }
            if ui.button("Shuffle").clicked() {
                let songs = Arc::new(self.c.store.album_songs(a).unwrap_or_default());
                self.actions.push(Action::Play {
                    order: (0..songs.len()).collect(),
                    songs,
                    start: 0,
                    shuffle: true,
                });
            }
            if ui.button("Go to Artist").clicked() {
                self.actions.push(Action::GoToArtist(a.artist.clone()));
            }
        });
    }

    /// Responsive, virtualized grid of album tiles.
    fn album_grid(&mut self, ui: &mut Ui, albums: &[AlbumRow], _recent: bool) {
        if albums.is_empty() {
            return self.empty(
                ui,
                if self.signed_in() {
                    "No albums yet."
                } else {
                    "Sign in to see your albums."
                },
            );
        }
        let gap = 18.0;
        let avail = ui.available_width() - 8.0;
        let cols = ((avail + gap) / (170.0 + gap)).floor().max(2.0) as usize;
        let w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = albums.len().div_ceil(cols);
        egui::ScrollArea::vertical()
            .id_salt("albums")
            .auto_shrink([false, false])
            .show_rows(ui, w + 44.0 + gap - 6.0, rows, |ui, range| {
                for r in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for a in albums.iter().skip(r * cols).take(cols) {
                            self.album_tile(ui, a, w);
                        }
                    });
                    ui.add_space(gap - 6.0);
                }
            });
    }

    fn artists_page(&mut self, ui: &mut Ui) {
        let artists = self.lib.artists.clone();
        self.header(ui, "Artists", Some(artists.len()));
        let f = self.filter.to_lowercase();
        let shown: Vec<_> = artists
            .iter()
            .filter(|a| f.is_empty() || a.name.to_lowercase().contains(&f))
            .collect();
        if shown.is_empty() {
            return self.empty(ui, "No artists.");
        }
        let pal = theme::palette(ui);
        egui::ScrollArea::vertical()
            .id_salt("artists")
            .auto_shrink([false, false])
            .show_rows(ui, 44.0, shown.len(), |ui, range| {
                for a in &shown[range] {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(8), pal.hover);
                    }
                    let c = rect.left_center() + vec2(22.0, 0.0);
                    ui.painter().circle_filled(c, 17.0, pal.placeholder);
                    let initial = a
                        .name
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string();
                    ui.painter().text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        initial,
                        egui::FontId::proportional(15.0),
                        pal.muted,
                    );
                    ui.painter().text(
                        rect.left_center() + vec2(52.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        &a.name,
                        egui::FontId::proportional(14.5),
                        pal.strong,
                    );
                    if resp.clicked() {
                        self.actions
                            .push(Action::Navigate(Page::Artist((*a).clone())));
                    }
                }
            });
    }

    fn local_page(&mut self, ui: &mut Ui) {
        let files = self.lib.local.clone();
        self.header(ui, "Lossless Files", Some(files.len()));
        let pal = theme::palette(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Your own FLAC/ALAC/WAV/AIFF files. Matching library songs play from these, bit-for-bit.")
                    .color(pal.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.scanning {
                    ui.spinner();
                } else if ui.button("Scan folders").clicked() {
                    self.scan();
                }
                if ui.button("Folders…").clicked() {
                    self.actions.push(Action::OpenSettings);
                }
            });
        });
        ui.add_space(theme::space::S);
        let f = self.filter.to_lowercase();
        let vis: Vec<usize> = (0..files.len())
            .filter(|&i| {
                let x = &files[i];
                f.is_empty()
                    || [&x.title, &x.artist, &x.album]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&f))
            })
            .collect();
        if vis.is_empty() {
            return self.empty(
                ui,
                "No files indexed yet. Add your music folder in Settings, then Scan.",
            );
        }
        let current = self
            .status
            .current
            .as_ref()
            .and_then(|c| c.local.as_ref().map(|l| l.path.clone()));
        TableBuilder::new(ui)
            .id_salt("local")
            .striped(false)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::remainder().at_least(160.0).clip(true))
            .column(Column::remainder().at_least(100.0).clip(true))
            .column(Column::remainder().at_least(100.0).clip(true))
            .column(Column::exact(56.0))
            .column(Column::exact(110.0))
            .header(24.0, |mut h| {
                for t in ["Title", "Artist", "Album", "Time", "Format"] {
                    h.col(|ui| {
                        ui.label(RichText::new(t).small().color(pal.faint));
                    });
                }
            })
            .body(|body| {
                body.rows(34.0, vis.len(), |mut row| {
                    let i = vis[row.index()];
                    let x: &LocalFile = &files[i];
                    let playing = current.as_ref() == Some(&x.path);
                    let tc = if playing { ACCENT } else { pal.strong };
                    row.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(&x.title).color(tc)).truncate());
                    });
                    row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&x.artist).color(pal.muted)).truncate(),
                        );
                    });
                    row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&x.album).color(pal.muted)).truncate(),
                        );
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(fmt_ms(x.duration_ms)).color(pal.faint));
                    });
                    row.col(|ui| {
                        widgets::badge(
                            ui,
                            &x.format_label(),
                            if x.lossless { LOSSLESS } else { pal.faint },
                        )
                    });
                    if row.response().double_clicked() {
                        let files_v: Vec<LocalFile> =
                            vis.iter().map(|&j| files[j].clone()).collect();
                        self.actions.push(Action::PlayLocal {
                            files: files_v,
                            start: row.index(),
                        });
                    }
                });
            });
    }

    fn collection_header(
        &mut self,
        ui: &mut Ui,
        h: Header<'_>,
        buttons: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let Header {
            art,
            fallback,
            kind,
            title,
            sub,
            meta,
        } = h;
        let pal = theme::palette(ui);
        ui.horizontal(|ui| {
            widgets::artwork(ui, art, 200.0, 12, fallback);
            ui.add_space(theme::space::L);
            ui.vertical(|ui| {
                // Centers the text block against the 200 pt artwork.
                ui.add_space(52.0);
                ui.label(
                    RichText::new(kind.to_uppercase())
                        .size(11.0)
                        .family(theme::semibold())
                        .extra_letter_spacing(0.8)
                        .color(pal.faint),
                );
                ui.label(
                    RichText::new(title)
                        .size(32.0)
                        .family(theme::display())
                        .color(pal.strong),
                );
                if !sub.is_empty() {
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(sub)
                                .size(19.0)
                                .family(theme::medium())
                                .color(ACCENT),
                        )
                        .sense(Sense::click()),
                    );
                    if r.clicked() {
                        self.actions.push(Action::GoToArtist(sub.to_string()));
                    }
                }
                ui.label(
                    RichText::new(meta)
                        .size(12.5)
                        .family(theme::light())
                        .color(pal.muted),
                );
                ui.add_space(theme::space::S);
                ui.horizontal(|ui| buttons(self, ui));
            });
        });
        ui.add_space(theme::space::L);
    }

    fn album_page(&mut self, ui: &mut Ui, a: &AlbumRow) {
        let songs = self.page_songs.clone();
        let total: u64 = songs.iter().filter_map(|s| s.duration_ms).sum();
        let lossless = songs
            .iter()
            .filter(|s| self.local_for(s).is_some_and(|l| l.lossless))
            .count();
        let mut meta = format!(
            "{} · {} songs, {}",
            year(a.release_date.as_deref()),
            songs.len(),
            fmt_total(total)
        );
        if let Some(g) = &a.genre {
            meta = format!("{g} · {meta}");
        }
        if lossless > 0 {
            meta.push_str(&format!(" · {lossless} lossless from your files"));
        } else if let Some(b) = uniform_badge(&songs) {
            // Said once here instead of on every track row.
            meta.push_str(&format!(" · {b}"));
        }
        let s2 = songs.clone();
        self.collection_header(
            ui,
            Header {
                art: a.artwork_url.as_deref(),
                fallback: Icon::Album,
                kind: "ALBUM",
                title: &a.name,
                sub: &a.artist,
                meta: &meta,
            },
            |app, ui| {
                if widgets::pill_button(ui, Some(Icon::Play), "Play", true).clicked() {
                    app.actions.push(Action::Play {
                        order: (0..s2.len()).collect(),
                        songs: s2.clone(),
                        start: 0,
                        shuffle: false,
                    });
                }
                if widgets::pill_button(ui, Some(Icon::Shuffle), "Shuffle", false).clicked() {
                    app.actions.push(Action::Play {
                        order: (0..s2.len()).collect(),
                        songs: s2.clone(),
                        start: 0,
                        shuffle: true,
                    });
                }
            },
        );
        self.song_list(ui, "album", &songs, TableKind::Album, false);
    }

    fn playlist_page(&mut self, ui: &mut Ui, p: &PlaylistRow) {
        let songs = self.page_songs.clone();
        let total: u64 = songs.iter().filter_map(|s| s.duration_ms).sum();
        let meta = format!(
            "{} songs, {}{}",
            songs.len(),
            fmt_total(total),
            if p.can_edit { "" } else { " · read-only" }
        );
        let s2 = songs.clone();
        let desc = p.description.clone().unwrap_or_default();
        self.collection_header(
            ui,
            Header {
                art: p.artwork_url.as_deref(),
                fallback: Icon::List,
                kind: "PLAYLIST",
                title: &p.name,
                sub: "",
                meta: &meta,
            },
            |app, ui| {
                if widgets::pill_button(ui, Some(Icon::Play), "Play", true).clicked() {
                    app.actions.push(Action::Play {
                        order: (0..s2.len()).collect(),
                        songs: s2.clone(),
                        start: 0,
                        shuffle: false,
                    });
                }
                if widgets::pill_button(ui, Some(Icon::Shuffle), "Shuffle", false).clicked() {
                    app.actions.push(Action::Play {
                        order: (0..s2.len()).collect(),
                        songs: s2.clone(),
                        start: 0,
                        shuffle: true,
                    });
                }
            },
        );
        if !desc.is_empty() {
            let pal = theme::palette(ui);
            ui.add(
                egui::Label::new(RichText::new(desc.lines().next().unwrap_or("")).color(pal.muted))
                    .truncate(),
            );
            ui.add_space(theme::space::S);
        }
        if songs.is_empty() {
            return self.empty(
                ui,
                "This playlist is empty. Right-click any song and choose “Add to Playlist”.",
            );
        }
        self.song_list(ui, "playlist", &songs, TableKind::Playlist, true);
    }

    fn catalog_page(&mut self, ui: &mut Ui, c: &CatalogPage) {
        let songs = self.catalog.get(&c.key).cloned();
        let (kind, icon) = match c.kind {
            CatalogKind::Album => ("ALBUM", Icon::Album),
            CatalogKind::Playlist => ("PLAYLIST", Icon::List),
            CatalogKind::ArtistTop => ("TOP SONGS", Icon::Person),
        };
        let meta = match &songs {
            Some(s) => {
                let total: u64 = s.iter().filter_map(|x| x.duration_ms).sum();
                let lossless = s.iter().filter(|x| x.has_trait("lossless")).count();
                let mut m = format!("{} songs, {}", s.len(), fmt_total(total));
                if !c.year.is_empty() {
                    m = format!("{} · {m}", c.year);
                }
                if lossless > 0 {
                    m.push_str(" · lossless on Apple devices");
                }
                m
            }
            None => "Loading…".into(),
        };
        let page = c.clone();
        self.collection_header(
            ui,
            Header {
                art: c.artwork.as_deref(),
                fallback: icon,
                kind,
                title: &c.title,
                sub: &c.subtitle,
                meta: &meta,
            },
            |app, ui| {
                if widgets::pill_button(ui, Some(Icon::Play), "Play", true).clicked() {
                    app.actions.push(Action::PlayCatalog(page.clone(), false));
                }
                if widgets::pill_button(ui, Some(Icon::Shuffle), "Shuffle", false).clicked() {
                    app.actions.push(Action::PlayCatalog(page.clone(), true));
                }
                if page.kind != CatalogKind::ArtistTop
                    && widgets::pill_button(ui, Some(Icon::Plus), "Add to Library", false).clicked()
                {
                    match page.kind {
                        CatalogKind::Album => {
                            app.actions.push(Action::AddAlbumToLibrary(AlbumRow {
                                id: page.id.clone(),
                                name: page.title.clone(),
                                ..Default::default()
                            }))
                        }
                        _ => app.actions.push(Action::AddPlaylistToLibrary(PlaylistRow {
                            id: page.id.clone(),
                            name: page.title.clone(),
                            ..Default::default()
                        })),
                    }
                }
            },
        );
        match songs {
            Some(s) => self.song_list(
                ui,
                &c.key,
                &s,
                if c.kind == CatalogKind::Album {
                    TableKind::Album
                } else {
                    TableKind::Full
                },
                false,
            ),
            None => {
                ui.spinner();
            }
        }
    }

    fn search_page(&mut self, ui: &mut Ui) {
        let pal = theme::palette(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Search")
                    .size(32.0)
                    .family(theme::display())
                    .color(pal.strong),
            );
            ui.add_space(theme::space::L);
            let before = self.search_scope;
            ui.selectable_value(
                &mut self.search_scope,
                SearchScope::AppleMusic,
                "Apple Music",
            );
            ui.selectable_value(&mut self.search_scope, SearchScope::Library, "Your Library");
            if before != self.search_scope && !self.search_text.trim().is_empty() {
                self.actions.push(Action::Search(self.search_text.clone()));
            }
        });
        ui.add_space(theme::space::S);
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.search_text)
                .hint_text("Artists, songs, albums, playlists")
                .desired_width(420.0)
                .margin(Margin::symmetric(12, 8)),
        );
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.actions.push(Action::Search(self.search_text.clone()));
        }
        if self.search.is_none()
            && !self.searching
            && self.page() == &Page::Search
            && self.search_text.is_empty()
        {
            resp.request_focus();
        }
        ui.add_space(theme::space::M);
        if self.searching {
            ui.spinner();
            return;
        }
        let Some(r) = self.search.clone() else {
            return self.empty(
                ui,
                "Search the whole Apple Music catalog, or just your library.",
            );
        };
        let library = self.search_scope == SearchScope::Library;
        egui::ScrollArea::vertical()
            .id_salt("search")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !r.songs.is_empty() {
                    widgets::section_title(ui, "Songs");
                    let n = r.songs.len().min(if library { 200 } else { 25 });
                    self.song_table(
                        ui,
                        "search-songs",
                        &r.songs,
                        &(0..n).collect::<Vec<_>>(),
                        TableKind::Full,
                        false,
                    );
                }
                if !r.albums.is_empty() {
                    widgets::section_title(ui, "Albums");
                    egui::ScrollArea::horizontal()
                        .id_salt("search-albums")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 18.0;
                                for a in &r.albums {
                                    if library {
                                        self.album_tile(ui, a, 160.0);
                                        continue;
                                    }
                                    let t = widgets::tile(
                                        ui,
                                        a.artwork_url.as_deref(),
                                        160.0,
                                        &a.name,
                                        &a.artist,
                                        Icon::Album,
                                    );
                                    let page = CatalogPage {
                                        key: format!("album:{}", a.id),
                                        kind: CatalogKind::Album,
                                        id: a.id.clone(),
                                        title: a.name.clone(),
                                        subtitle: a.artist.clone(),
                                        artwork: a.artwork_url.clone(),
                                        year: year(a.release_date.as_deref()),
                                    };
                                    if widgets::tile_play_clicked(&t, 160.0) {
                                        self.actions.push(Action::PlayCatalog(page.clone(), false));
                                    } else if t.clicked() {
                                        self.actions
                                            .push(Action::Navigate(Page::Catalog(page.clone())));
                                    }
                                    t.context_menu(|ui| {
                                        if ui.button("Add to Library").clicked() {
                                            self.actions.push(Action::AddAlbumToLibrary(a.clone()));
                                        }
                                    });
                                }
                            });
                        });
                }
                if !r.artists.is_empty() {
                    widgets::section_title(ui, "Artists");
                    ui.horizontal_wrapped(|ui| {
                        for a in &r.artists {
                            if ui.button(&a.name).clicked() {
                                if library {
                                    self.actions.push(Action::Navigate(Page::Artist(a.clone())));
                                } else {
                                    self.actions.push(Action::Navigate(Page::Catalog(
                                        CatalogPage {
                                            key: format!("artist:{}", a.id),
                                            kind: CatalogKind::ArtistTop,
                                            id: a.id.clone(),
                                            title: a.name.clone(),
                                            subtitle: String::new(),
                                            artwork: None,
                                            year: String::new(),
                                        },
                                    )));
                                }
                            }
                        }
                    });
                }
                if !r.playlists.is_empty() {
                    widgets::section_title(ui, "Playlists");
                    egui::ScrollArea::horizontal()
                        .id_salt("search-playlists")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 18.0;
                                for p in &r.playlists {
                                    let t = widgets::tile(
                                        ui,
                                        p.artwork_url.as_deref(),
                                        160.0,
                                        &p.name,
                                        if library {
                                            "Your playlist"
                                        } else {
                                            "Apple Music"
                                        },
                                        Icon::List,
                                    );
                                    if t.clicked() {
                                        if library {
                                            self.actions
                                                .push(Action::Navigate(Page::Playlist(p.clone())));
                                        } else {
                                            self.actions.push(Action::Navigate(Page::Catalog(
                                                CatalogPage {
                                                    key: format!("playlist:{}", p.id),
                                                    kind: CatalogKind::Playlist,
                                                    id: p.id.clone(),
                                                    title: p.name.clone(),
                                                    subtitle: String::new(),
                                                    artwork: p.artwork_url.clone(),
                                                    year: String::new(),
                                                },
                                            )));
                                        }
                                    }
                                    if !library {
                                        t.context_menu(|ui| {
                                            if ui.button("Add to Library").clicked() {
                                                self.actions
                                                    .push(Action::AddPlaylistToLibrary(p.clone()));
                                            }
                                        });
                                    }
                                }
                            });
                        });
                }
                if r.songs.is_empty()
                    && r.albums.is_empty()
                    && r.artists.is_empty()
                    && r.playlists.is_empty()
                {
                    self.empty(ui, &format!("No results for “{}”.", r.term));
                }
                ui.add_space(theme::space::XL);
            });
    }

    // ------------------------------------------------------------------
    // Song tables
    // ------------------------------------------------------------------

    /// Filtered, scrollable song table filling the rest of the page.
    fn song_list(
        &mut self,
        ui: &mut Ui,
        id: &str,
        songs: &Arc<Vec<SongRow>>,
        kind: TableKind,
        filterable: bool,
    ) {
        let f = if filterable {
            self.filter.to_lowercase()
        } else {
            String::new()
        };
        let vis: Vec<usize> = (0..songs.len())
            .filter(|&i| {
                let s = &songs[i];
                f.is_empty()
                    || [&s.name, &s.artist, &s.album]
                        .iter()
                        .any(|x| x.to_lowercase().contains(&f))
            })
            .collect();
        if vis.is_empty() {
            let msg = if !f.is_empty() {
                "Nothing matches the filter."
            } else if !self.signed_in() {
                "Sign in to see your library."
            } else if self.syncing.is_some() {
                "Syncing your library…"
            } else {
                "Nothing here yet."
            };
            return self.empty(ui, msg);
        }
        self.song_table(ui, id, songs, &vis, kind, true);
    }

    fn song_table(
        &mut self,
        ui: &mut Ui,
        id: &str,
        songs: &Arc<Vec<SongRow>>,
        vis: &[usize],
        kind: TableKind,
        fill: bool,
    ) {
        let pal = theme::palette(ui);
        let current = self.status.current.as_ref().map(|c| c.song.id.clone());
        let playing = self.status.state == PlayState::Playing;
        let show_art = kind != TableKind::Album;
        let show_album = kind != TableKind::Album;
        let row_h = if show_art { 44.0 } else { 36.0 };
        let playlists = self.editable_playlists();
        // An album page already names a shared quality in its header.
        let hide_badge = kind == TableKind::Album && uniform_badge(songs).is_some();

        let mut table = TableBuilder::new(ui)
            .id_salt(id)
            .striped(false)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(if show_art { 44.0 } else { 30.0 }))
            .column(Column::remainder().at_least(160.0).clip(true))
            .column(Column::remainder().at_least(100.0).clip(true));
        if show_album {
            table = table.column(Column::remainder().at_least(100.0).clip(true));
        }
        table = table
            .column(Column::exact(26.0))
            .column(Column::exact(48.0))
            .column(Column::exact(96.0));
        if !fill {
            table = table.vscroll(false);
        } else {
            table = table.auto_shrink([false, false]);
        }

        table
            .header(22.0, |mut h| {
                let mut cols = vec![if show_art { "" } else { "#" }, "Title", "Artist"];
                if show_album {
                    cols.push("Album");
                }
                cols.extend(["", "Time", ""]);
                for t in cols {
                    h.col(|ui| {
                        ui.label(RichText::new(t).small().color(pal.faint));
                    });
                }
            })
            .body(|body| {
                body.rows(row_h, vis.len(), |mut row| {
                    let pos = row.index();
                    let s = &songs[vis[pos]];
                    let is_cur = current.as_deref() == Some(s.id.as_str());
                    row.set_selected(self.selected.as_deref() == Some(s.id.as_str()));
                    let tc = if is_cur { ACCENT } else { pal.strong };
                    row.col(|ui| {
                        if show_art {
                            let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                            widgets::paint_artwork(ui, r, s.artwork_url.as_deref(), 4, Icon::Note);
                            if is_cur {
                                ui.painter().rect_filled(r, CornerRadius::same(4), Color32::from_black_alpha(110));
                                widgets::paint_icon(ui.painter(), r.shrink(11.0), if playing { Icon::Volume } else { Icon::Pause }, Color32::WHITE);
                            }
                        } else if is_cur {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            widgets::paint_icon(ui.painter(), r, if playing { Icon::Volume } else { Icon::Pause }, ACCENT);
                        } else {
                            ui.label(RichText::new(s.track_number.map(|n| n.to_string()).unwrap_or_default()).color(pal.faint));
                        }
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(&s.name).color(tc)).truncate());
                        if s.content_rating.as_deref() == Some("explicit") {
                            widgets::badge(ui, "E", pal.faint);
                        }
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(&s.artist).color(pal.muted)).truncate());
                    });
                    if show_album {
                        row.col(|ui| {
                            ui.add(egui::Label::new(RichText::new(&s.album).color(pal.muted)).truncate());
                        });
                    }
                    row.col(|ui| match self.ratings.get(&s.id) {
                        Some(1) => {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            widgets::paint_icon(ui.painter(), r, Icon::HeartFilled, ACCENT);
                        }
                        Some(-1) => {
                            ui.label(RichText::new("↓").color(pal.faint)).on_hover_text("Suggest less");
                        }
                        _ => {}
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(fmt_ms(s.duration_ms)).color(pal.faint));
                    });
                    row.col(|ui| match self.local_for(s) {
                        Some(l) if l.lossless => {
                            widgets::badge(ui, &l.format_label(), LOSSLESS);
                        }
                        _ => {
                            let b = s.quality_badge();
                            if !b.is_empty() && !hide_badge {
                                ui.label(RichText::new(b).small().color(pal.faint))
                                    .on_hover_text("Apple offers this in lossless on its own devices. rMhusic streams it in AAC 256; add your own lossless copy to hear it lossless here.");
                            }
                        }
                    });

                    let resp = row.response();
                    if resp.clicked() {
                        self.selected = Some(s.id.clone());
                    }
                    if resp.double_clicked() {
                        self.actions.push(Action::Play { songs: songs.clone(), order: vis.to_vec(), start: pos, shuffle: false });
                    }
                    resp.context_menu(|ui| {
                        self.selected = Some(s.id.clone());
                        if ui.button("Play").clicked() {
                            self.actions.push(Action::Play { songs: songs.clone(), order: vis.to_vec(), start: pos, shuffle: false });
                        }
                        self.song_menu(ui, s, &playlists);
                    });
                });
            });
    }

    /// Context-menu items shared by every place a song appears.
    fn song_menu(&mut self, ui: &mut Ui, s: &SongRow, playlists: &[PlaylistRow]) {
        if ui.button("Play Next").clicked() {
            self.actions.push(Action::PlayNext(s.clone()));
        }
        if ui.button("Add to Up Next").clicked() {
            self.actions.push(Action::Enqueue(s.clone()));
        }
        if s.id.starts_with("file:") {
            return;
        }
        ui.separator();
        let in_library = self.in_library.contains(&s.id);
        if !in_library && ui.button("Add to Library").clicked() {
            self.actions.push(Action::AddSongToLibrary(s.clone()));
        }
        let playlists = if playlists.is_empty() {
            self.editable_playlists()
        } else {
            playlists.to_vec()
        };
        ui.menu_button("Add to Playlist", |ui| {
            if ui.button("New Playlist…").clicked() {
                self.actions.push(Action::NewPlaylist(vec![s.clone()]));
            }
            if !playlists.is_empty() {
                ui.separator();
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for p in &playlists {
                        if ui.button(&p.name).clicked() {
                            self.actions
                                .push(Action::AddToPlaylist(p.clone(), vec![s.clone()]));
                        }
                    }
                });
        });
        ui.separator();
        let rating = self.ratings.get(&s.id).copied().unwrap_or(0);
        if ui
            .button(if rating == 1 { "Unlove" } else { "Love" })
            .clicked()
        {
            self.actions.push(Action::Rate(s.clone(), 1));
        }
        if ui
            .button(if rating == -1 {
                "Undo Suggest Less"
            } else {
                "Suggest Less"
            })
            .clicked()
        {
            self.actions.push(Action::Rate(s.clone(), -1));
        }
        ui.separator();
        if in_library && ui.button("Go to Album").clicked() {
            self.actions.push(Action::GoToAlbumOf(s.clone()));
        }
        if ui.button("Go to Artist").clicked() {
            self.actions.push(Action::GoToArtist(s.artist.clone()));
        }
    }

    // ------------------------------------------------------------------
    // Dialogs & toasts
    // ------------------------------------------------------------------

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut keep = true;
        let modal = egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            match &mut dialog {
                Dialog::NewPlaylist { name, songs } => {
                    ui.heading("New Playlist");
                    if let Some(s) = songs.first() {
                        ui.label(format!("Starting with “{}”", s.name));
                    }
                    ui.add_space(theme::space::S);
                    let r = ui.add(egui::TextEdit::singleline(name).hint_text("Playlist name").desired_width(f32::INFINITY));
                    r.request_focus();
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(theme::space::M);
                    ui.horizontal(|ui| {
                        let create = widgets::pill_button(ui, None, "Create", true).clicked() || enter;
                        if create && !name.trim().is_empty() {
                            let res = crate::sync::edit::create_playlist(&self.c.store, name.trim(), None, songs);
                            self.edit(res.map(|_| ()), format!("Created “{}”", name.trim()));
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::SignOut => {
                    ui.heading("Sign out of Apple Music?");
                    ui.label("rMhusic forgets your sign-in and its copy of your library. Your Apple Music library itself is not changed.");
                    ui.add_space(theme::space::M);
                    ui.horizontal(|ui| {
                        if widgets::pill_button(ui, None, "Sign Out", true).clicked() {
                            self.sign_out();
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Settings(d) => {
                    keep = self.settings_ui(ui, d);
                }
            }
        });
        if modal.should_close() && !matches!(dialog, Dialog::NewPlaylist { .. }) {
            keep = false;
        }
        if !keep && matches!(dialog, Dialog::Settings(_)) {
            // Saved: the new choice. Cancelled or dismissed: undo the preview.
            theme::set_appearance(ctx, self.c.config.appearance);
        }
        if keep {
            self.dialog = Some(dialog);
        }
    }

    fn settings_ui(&mut self, ui: &mut Ui, d: &mut SettingsDraft) -> bool {
        let pal = theme::palette(ui);
        let mut keep = true;
        ui.heading("Settings");
        ui.add_space(theme::space::S);
        ui.label(RichText::new("Account").family(theme::semibold()));
        ui.horizontal(|ui| {
            if self.signed_in() {
                ui.label(RichText::new("Signed in to Apple Music").color(LOSSLESS));
                if ui.button("Sign Out…").clicked() {
                    self.dialog_next = true;
                }
            } else if self.has_credentials() {
                ui.label(RichText::new("Not signed in").color(pal.muted));
                if ui.button("Sign In").clicked() {
                    self.actions.push(Action::SignIn);
                }
            } else {
                ui.label(RichText::new("Apple Music access not set up").color(pal.muted));
            }
        });
        if let Some(t) = self.c.store.meta("last_sync").ok().flatten() {
            ui.label(
                RichText::new(format!(
                    "Last synced {}",
                    t.get(..16).unwrap_or(&t).replace('T', " ")
                ))
                .small()
                .color(pal.faint),
            );
        }
        ui.separator();

        ui.label(RichText::new("Appearance").family(theme::semibold()));
        ui.horizontal(|ui| {
            use crate::config::Appearance;
            let before = d.config.appearance;
            ui.selectable_value(&mut d.config.appearance, Appearance::System, "System");
            ui.selectable_value(&mut d.config.appearance, Appearance::Light, "Light");
            ui.selectable_value(&mut d.config.appearance, Appearance::Dark, "Dark");
            if d.config.appearance != before {
                // Preview right away; Cancel puts the saved choice back.
                theme::set_appearance(ui.ctx(), d.config.appearance);
            }
        });
        ui.separator();

        ui.label(RichText::new("Lossless files").family(theme::semibold()));
        ui.checkbox(
            &mut d.config.prefer_local_lossless,
            "Play my lossless copy instead of streaming when I have one",
        );
        let mut remove = None;
        for (i, dir) in d.config.music_dirs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(dir.display().to_string());
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            d.config.music_dirs.remove(i);
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut d.new_dir)
                    .hint_text("/path/to/Music")
                    .desired_width(280.0),
            );
            if ui.button("Add folder").clicked() && !d.new_dir.trim().is_empty() {
                let p = std::path::PathBuf::from(d.new_dir.trim());
                if p.is_dir() {
                    let p = std::fs::canonicalize(&p).unwrap_or(p);
                    if !d.config.music_dirs.contains(&p) {
                        d.config.music_dirs.push(p);
                    }
                    d.new_dir.clear();
                } else {
                    self.toast("That folder doesn't exist.", true);
                }
            }
        });
        ui.separator();

        ui.label(RichText::new("Sync").family(theme::semibold()));
        ui.horizontal(|ui| {
            ui.label("Sync every");
            ui.add(
                egui::DragValue::new(&mut d.config.auto_sync_minutes)
                    .range(0..=1440)
                    .suffix(" min"),
            );
            ui.label(
                RichText::new("(0 = only manually)")
                    .small()
                    .color(pal.faint),
            );
        });
        ui.checkbox(&mut d.config.sync_ratings, "Sync loves and dislikes");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.syncing.is_none() && self.signed_in(),
                    egui::Button::new("Sync now"),
                )
                .clicked()
            {
                self.actions.push(Action::Sync);
            }
            if let Some(p) = &self.syncing {
                ui.spinner();
                ui.label(RichText::new(p).small().color(pal.muted));
            } else if self.pending_changes > 0 {
                ui.label(
                    RichText::new(format!(
                        "{} change(s) waiting to be sent",
                        self.pending_changes
                    ))
                    .small()
                    .color(pal.muted),
                );
            }
        });
        ui.separator();
        ui.label(RichText::new("Streaming").family(theme::semibold()));
        if crate::webplayer::supported() {
            ui.checkbox(
                &mut d.config.builtin_player,
                "Play in rMhusic's own player window instead of a browser tab",
            );
        }
        ui.label(
            RichText::new(
                "Full tracks stream through Apple's MusicKit, running in a player that rMhusic controls. \
                 Apple decides the stream quality; for guaranteed lossless, add your own lossless files.",
            )
            .small()
            .color(pal.muted),
        );
        if ui.button("Open player").clicked() {
            self.actions.push(Action::SignIn);
        }
        ui.add_space(theme::space::M);
        ui.horizontal(|ui| {
            if widgets::pill_button(ui, None, "Save", true).clicked() {
                self.save_settings(d.clone());
                keep = false;
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    fn draw_toasts(&mut self, ctx: &egui::Context) {
        // Sync status + settings button live in the bottom-left corner of the content area.
        let pal = {
            let mut p = None;
            egui::Area::new(egui::Id::unique("corner"))
                .pivot(egui::Align2::RIGHT_TOP)
                .fixed_pos(self.content_rect.right_top() + vec2(-theme::space::L, theme::space::L))
                .show(ctx, |ui| {
                    let pal = theme::palette(ui);
                    p = Some(pal);
                    ui.horizontal(|ui| {
                        if let Some(prog) = &self.syncing {
                            ui.spinner();
                            ui.label(RichText::new(prog).small().color(pal.muted));
                        } else if self.signed_in()
                            && widgets::icon_button(ui, Icon::Sync, 14.0, pal.muted, "Sync now")
                                .clicked()
                        {
                            self.actions.push(Action::Sync);
                        }
                        if widgets::icon_button(ui, Icon::Gear, 15.0, pal.muted, "Settings")
                            .clicked()
                        {
                            self.actions.push(Action::OpenSettings);
                        }
                    });
                });
            p
        };
        if std::mem::take(&mut self.dialog_next) {
            self.dialog = Some(Dialog::SignOut);
        }
        let Some(pal) = pal else { return };
        let toasts = self.toasts.clone();
        for (i, (msg, err, born)) in toasts.iter().rev().enumerate() {
            // Fade and rise in, then fade out before the toast is dropped.
            let age = born.elapsed().as_secs_f32();
            let enter = theme::ease_out(age / theme::SMOOTH);
            let exit = ((TOAST_SECS - age) / 0.4).clamp(0.0, 1.0);
            egui::Area::new(egui::Id::unique(("toast", i)))
                .anchor(
                    egui::Align2::RIGHT_BOTTOM,
                    vec2(-24.0, -118.0 - i as f32 * 54.0 + 12.0 * (1.0 - enter)),
                )
                .interactable(false)
                .show(ctx, |ui| {
                    ui.multiply_opacity(enter * exit);
                    if enter < 1.0 || exit < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    egui::Frame::new()
                        .fill(if *err {
                            Color32::from_rgb(150, 40, 50)
                        } else {
                            pal.glass.gamma_multiply(1.4)
                        })
                        .stroke(egui::Stroke::new(1.0, pal.glass_stroke))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(16, 12))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 4],
                            blur: 16,
                            spread: 0,
                            color: Color32::from_black_alpha(60),
                        })
                        .show(ui, |ui| {
                            ui.set_max_width(420.0);
                            ui.label(RichText::new(msg).color(if *err {
                                Color32::WHITE
                            } else {
                                pal.strong
                            }));
                        });
                });
        }
    }
}

/// How long a toast stays up, in seconds.
pub(crate) const TOAST_SECS: f32 = 6.0;

/// The quality every song shares, if they all share a non-empty one.
fn uniform_badge(songs: &[SongRow]) -> Option<&'static str> {
    let first = songs.first()?.quality_badge();
    (!first.is_empty() && songs.iter().all(|s| s.quality_badge() == first)).then_some(first)
}
