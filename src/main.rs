//! Super Simple File Manager, built on Rune.
//!
//! A deliberately small file browser: a hideable places panel on the left, a
//! toolbar with history and an address bar on top, an icon grid or a detail
//! list in the middle, and a status bar with item counts, free space and (in
//! icon mode) a zoom slider at the bottom.

mod fs;
mod icons;
mod places;
mod thumbs;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fs::{Entry, FileKind, Kind};
use places::Places;
use rune::edit::TextEdit;
use rune::tok::{self, Theme};
use rune::{
    Align, AppSpec, Color, Cx, El, GrowthSpec, Image, ImageCache, Key, KeyEvent, Latest,
    ScrollSpec, SurfaceFit, Tx, Waker, col, el, icon, row, text,
};
use rune_kit::glyphs::{FILE, FILE_CODE, FILE_IMAGE, FILE_TEXT, FOLDER, STAR, STAR_FILLED};
use rune_kit::{
    ControlSize, Divider, IconButton, IconButtonVariant, Kit, PaletteSeed, ScrollBar, Slider,
    TextInput, root,
};

const TOP_BAR_HEIGHT: f32 = 48.0;
const BOTTOM_BAR_HEIGHT: f32 = 36.0;
const SIDEBAR_WIDTH: f32 = 200.0;
const ROW_HEIGHT: f32 = 30.0;
const MIN_ZOOM: f32 = 64.0;
const MAX_ZOOM: f32 = 160.0;
const DEFAULT_ZOOM: f32 = 96.0;

/// The app's accent: teal #008080, in OKLCH.
fn teal() -> Color {
    rune::oklch(0.543, 0.093, 194.77)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    Grid,
    List,
}

impl ViewMode {
    fn toggled(self) -> ViewMode {
        match self {
            ViewMode::Grid => ViewMode::List,
            ViewMode::List => ViewMode::Grid,
        }
    }

    fn icon(self) -> &'static rune::Icon {
        match self {
            ViewMode::Grid => &icons::GRID,
            ViewMode::List => &icons::LIST,
        }
    }

    fn action(self) -> &'static str {
        match self {
            ViewMode::Grid => "Switch to list view",
            ViewMode::List => "Switch to icon view",
        }
    }
}

struct State {
    cwd: PathBuf,
    /// The visible entries of `cwd`, sorted directories first.
    entries: Vec<Entry>,
    /// How many entries in `cwd` are hidden by their leading dot.
    hidden: usize,
    show_hidden: bool,
    selected: Option<usize>,
    history: Vec<PathBuf>,
    hist: usize,
    address: TextEdit,
    view: ViewMode,
    zoom: f32,
    sidebar: bool,
    places: Places,
    free: Option<u64>,
    error: Option<String>,
    cache: Option<Arc<ImageCache>>,
    /// Thumbnails by the file they belong to (a video maps to its generated PNG).
    thumbs: BTreeMap<PathBuf, Image>,
    /// Video thumbnails generated in the background.
    thumb_jobs: Latest<Vec<(PathBuf, PathBuf)>>,
    video_pending: HashSet<PathBuf>,
    dark: bool,
}

impl State {
    fn start_dir() -> PathBuf {
        std::env::args()
            .skip(1)
            .map(PathBuf::from)
            .find(|p| p.is_dir())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    fn at(start: PathBuf) -> State {
        let start = std::fs::canonicalize(&start).unwrap_or(start);
        let mut state = State {
            cwd: start.clone(),
            entries: Vec::new(),
            hidden: 0,
            show_hidden: false,
            selected: None,
            history: vec![start.clone()],
            hist: 0,
            address: TextEdit::new(start.display().to_string()),
            view: ViewMode::Grid,
            zoom: DEFAULT_ZOOM,
            sidebar: true,
            places: Places::load(),
            free: None,
            error: None,
            cache: None,
            thumbs: BTreeMap::new(),
            thumb_jobs: Latest::default(),
            video_pending: HashSet::new(),
            dark: true,
        };
        state.load(start);
        state
    }

    /// Lists `dir` without touching history. Keeps the old view on failure.
    fn load(&mut self, dir: PathBuf) -> bool {
        let all = match fs::read_dir(&dir) {
            Ok(all) => all,
            Err(error) => {
                self.error = Some(format!("{}: {error}", dir.display()));
                return false;
            }
        };
        self.hidden = all.iter().filter(|e| e.hidden).count();
        self.entries = all
            .into_iter()
            .filter(|e| self.show_hidden || !e.hidden)
            .collect();
        self.cwd = dir.clone();
        self.address = TextEdit::new(dir.display().to_string());
        self.selected = None;
        self.free = fs::free_space(&dir);
        self.error = None;
        self.video_pending.clear();
        // Only the current folder's thumbnails stay resident; the shared
        // decoder cache keeps what other views still hold.
        let keep: HashSet<PathBuf> = self
            .entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        self.thumbs.retain(|path, _| keep.contains(path));
        self.request_thumbs();
        true
    }

    fn navigate(&mut self, path: PathBuf) {
        let path = normalize(&path, &self.cwd);
        if !path.is_dir() {
            self.error = Some(format!("{}: not a folder", path.display()));
            return;
        }
        if path == self.cwd {
            return;
        }
        if self.load(path.clone()) {
            self.history.truncate(self.hist + 1);
            self.history.push(path);
            self.hist = self.history.len() - 1;
        }
    }

    fn back(&mut self) {
        if self.hist > 0 {
            let target = self.history[self.hist - 1].clone();
            if self.load(target) {
                self.hist -= 1;
            }
        }
    }

    fn forward(&mut self) {
        if self.hist + 1 < self.history.len() {
            let target = self.history[self.hist + 1].clone();
            if self.load(target) {
                self.hist += 1;
            }
        }
    }

    fn parent(&mut self) {
        if let Some(parent) = self.cwd.parent() {
            self.navigate(parent.to_path_buf());
        }
    }

    fn refresh(&mut self) {
        let selected = self
            .selected
            .and_then(|i| self.entries.get(i))
            .map(|e| e.path.clone());
        let cwd = self.cwd.clone();
        if self.load(cwd) {
            self.selected =
                selected.and_then(|path| self.entries.iter().position(|e| e.path == path));
        }
    }

    fn open_index(&mut self, index: usize, tx: &mut Tx) {
        let Some(entry) = self.entries.get(index).cloned() else {
            return;
        };
        match entry.kind {
            Kind::Dir => self.navigate(entry.path),
            _ => {
                let _ = tx.open_path(&entry.path);
            }
        }
    }

    fn open_selected(&mut self, tx: &mut Tx) {
        if let Some(index) = self.selected {
            self.open_index(index, tx);
        }
    }

    fn move_selection(&mut self, delta: isize) {
        if self.entries.is_empty() {
            return;
        }
        let last = self.entries.len() - 1;
        let next = match self.selected {
            None if delta < 0 => last,
            None => 0,
            Some(index) => (index as isize + delta).clamp(0, last as isize) as usize,
        };
        self.selected = Some(next);
    }

    /// Scrolls the selected entry into view after the selection moved by key.
    fn reveal_selection(&self, tx: &mut Tx) {
        let Some(entry) = self.selected.and_then(|index| self.entries.get(index)) else {
            return;
        };
        let prefix = match self.view {
            ViewMode::Grid => "entry",
            ViewMode::List => "row",
        };
        tx.scroll_into_view(format!("{prefix}-{}", entry.path.display()));
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.refresh();
    }

    fn toggle_pin(&mut self) {
        self.places.toggle(&self.cwd);
        self.places.save();
    }

    fn address_submitted(&mut self, tx: &mut Tx) {
        let raw = self.address.text.trim().to_string();
        if raw.is_empty() {
            return;
        }
        let path = normalize(&expand_tilde(&raw), &self.cwd);
        if path.is_dir() {
            self.navigate(path);
        } else if path.is_file() {
            let _ = tx.open_path(&path);
        } else {
            self.error = Some(format!("{}: not found", path.display()));
        }
    }

    /// Queues thumbnails for the visible entries: images decode through Rune,
    /// videos go through the optional external thumbnailer in one batch.
    fn request_thumbs(&mut self) {
        let Some(cache) = self.cache.clone() else {
            return;
        };
        let thumbnailer = thumbs::thumbnailer();
        let mut batch: Vec<(PathBuf, PathBuf)> = Vec::new();
        for entry in &self.entries {
            if entry.kind != Kind::File {
                continue;
            }
            if fs::is_thumbnail_image(&entry.name) {
                self.thumbs.entry(entry.path.clone()).or_insert_with(|| {
                    cache.file(&entry.path, thumbs::THUMB_PT, thumbs::THUMB_SCALE)
                });
            } else if fs::is_video(&entry.name) && thumbnailer.is_some() {
                let out = thumbs::thumb_path(&entry.path);
                if out.is_file() {
                    self.thumbs
                        .entry(entry.path.clone())
                        .or_insert_with(|| cache.file(&out, thumbs::THUMB_PT, thumbs::THUMB_SCALE));
                } else if !self.video_pending.contains(&entry.path) {
                    batch.push((entry.path.clone(), out));
                }
            }
        }
        if batch.is_empty() {
            return;
        }
        batch.truncate(48);
        for (video, _) in &batch {
            self.video_pending.insert(video.clone());
        }
        let Some(thumbnailer) = thumbnailer else {
            return;
        };
        self.thumb_jobs.request(batch, move |batch| {
            batch
                .into_iter()
                .filter(|(video, out)| thumbs::generate(video, out, &thumbnailer))
                .collect()
        });
    }
}

/// Makes `path` absolute against `base` and resolves `.`/`..` and symlinks
/// when the path exists.
fn normalize(path: &Path, base: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    std::fs::canonicalize(&joined).unwrap_or(joined)
}

fn expand_tilde(path: &str) -> PathBuf {
    if path == "~" || path.starts_with("~/") {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        return home.join(path.trim_start_matches('~').trim_start_matches('/'));
    }
    PathBuf::from(path)
}

fn theme(s: &State) -> Theme {
    tok::theme(s.dark)
}

/// The neutral Rune palette with the app's teal accent.
fn kit(s: &State) -> Kit {
    let t = theme(s);
    let accent = teal();
    let mut k = Kit::from_palette(PaletteSeed {
        bg: t.bg,
        fg: t.text,
        accent,
    });
    k.c.bg_icon_button_contrast = accent;
    k
}

fn setup(s: &mut State, waker: Waker) {
    s.cache = Some(Arc::new(ImageCache::new(waker.clone())));
    s.thumb_jobs.set_waker(waker);
    s.request_thumbs();
}

fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    let Some(done) = s.thumb_jobs.take() else {
        return false;
    };
    if let Some(cache) = &s.cache {
        for (video, png) in done {
            s.video_pending.remove(&video);
            let image = cache.file(&png, thumbs::THUMB_PT, thumbs::THUMB_SCALE);
            s.thumbs.insert(video, image);
        }
    }
    true
}

fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Enter => {
            s.open_selected(tx);
            true
        }
        Key::Backspace => {
            s.parent();
            true
        }
        Key::Escape => {
            s.selected = None;
            true
        }
        Key::Up | Key::Left => {
            s.move_selection(-1);
            s.reveal_selection(tx);
            true
        }
        Key::Down | Key::Right => {
            s.move_selection(1);
            s.reveal_selection(tx);
            true
        }
        Key::BrowserBack => {
            s.back();
            true
        }
        Key::BrowserForward => {
            s.forward();
            true
        }
        Key::Command('h') => {
            s.toggle_hidden();
            true
        }
        Key::Command('l') => {
            tx.focus("address", true);
            true
        }
        Key::Command('r') => {
            s.refresh();
            true
        }
        Key::Command('b') => {
            s.sidebar = !s.sidebar;
            true
        }
        _ => false,
    }
}

fn view(s: &State, _cx: &mut Cx<State>) -> El {
    let k = kit(s);
    let t = theme(s);
    let content = col()
        .key("app")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(top_bar(s, &k))
        .child(Divider::horizontal().build(&k))
        .child(
            row()
                .key("body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(sidebar(s, &k))
                .child(main_area(s, &k)),
        )
        .child(Divider::horizontal().build(&k))
        .child(bottom_bar(s, &k));
    root(content, Vec::new())
}

fn nav_button(
    k: &Kit,
    glyph: &'static rune::Icon,
    label: &'static str,
    enabled: bool,
    pressed: bool,
    action: impl Fn(&mut State) + 'static,
) -> El {
    IconButton::new(glyph)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .label(label)
        .disabled(!enabled)
        .pressed(pressed)
        .on_press(action)
        .build(k)
}

fn top_bar(s: &State, k: &Kit) -> El {
    let t = theme(s);
    let address = TextInput::new(&s.address)
        .leading_icon(&FOLDER)
        .leading_icon_size(14.0)
        .width(None)
        .label("Address")
        .placeholder("Type a path and press Enter")
        .on_edit(|s: &mut State| &mut s.address)
        .on_submit(|s: &mut State, tx: &mut Tx| s.address_submitted(tx))
        .build(k)
        .key("address");
    let pinned = s.places.contains(&s.cwd);
    let star = IconButton::new(if pinned { &STAR_FILLED } else { &STAR })
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .label(if pinned {
            "Unpin this place"
        } else {
            "Pin this place"
        })
        .pressed(pinned)
        .on_press(|s: &mut State| s.toggle_pin())
        .build(k)
        .key("star");
    row()
        .key("topbar")
        .w_full()
        .h(TOP_BAR_HEIGHT)
        .px(8.0)
        .gap(2.0)
        .center_y()
        .fill(t.bg)
        .child(nav_button(
            k,
            &icons::SIDEBAR,
            "Toggle places panel",
            true,
            s.sidebar,
            |s| s.sidebar = !s.sidebar,
        ))
        .child(nav_button(
            k,
            &icons::BACK,
            "Back",
            s.hist > 0,
            false,
            |s| s.back(),
        ))
        .child(nav_button(
            k,
            &icons::FORWARD,
            "Forward",
            s.hist + 1 < s.history.len(),
            false,
            |s| s.forward(),
        ))
        .child(nav_button(
            k,
            &icons::UP,
            "Parent folder",
            s.cwd.parent().is_some(),
            false,
            |s| s.parent(),
        ))
        .child(nav_button(
            k,
            &icons::REFRESH,
            "Refresh",
            true,
            false,
            |s| s.refresh(),
        ))
        .child(nav_button(
            k,
            s.view.icon(),
            s.view.action(),
            true,
            false,
            |s| s.view = s.view.toggled(),
        ))
        .child(el().grow(1.0).min_w(0.0).child(address))
        .child(star)
}

fn sidebar(s: &State, k: &Kit) -> El {
    if !s.sidebar {
        return el();
    }
    let t = theme(s);
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut items = Vec::new();
    for place in &s.places.items {
        let selected = place.path == s.cwd;
        let glyph: &'static rune::Icon = if place.path == home {
            &icons::HOME
        } else if place.path == Path::new("/") {
            &icons::DRIVE
        } else {
            &FOLDER
        };
        let path = place.path.clone();
        items.push(
            k.interactive(
                row()
                    .key(format!("place-{}", place.path.display()))
                    .role("button")
                    .label(format!("Open {}", place.name))
                    .focusable(true)
                    .h(32.0)
                    .w_full()
                    .px(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(k.radius.sm)
                    .fill(if selected {
                        k.c.bg_accent.alpha(0.18)
                    } else {
                        Color::TRANSPARENT
                    })
                    .on_press(move |s: &mut State| s.navigate(path.clone()))
                    .child(icon(glyph, 16.0).color(if selected {
                        k.c.bg_accent
                    } else {
                        k.c.text_muted
                    }))
                    .child(
                        text(&place.name)
                            .font(k.ty.ui_compact)
                            .color(if selected { t.text } else { t.text_secondary })
                            .truncate()
                            .min_w(0.0),
                    ),
            ),
        );
    }
    col()
        .key("sidebar")
        .w(SIDEBAR_WIDTH)
        .h_full()
        .fill(t.card)
        .child(
            col()
                .key("sidebar-inner")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(8.0)
                .gap(2.0)
                .child(
                    text("PLACES")
                        .font(k.ty.small)
                        .color(k.c.text_faint)
                        .px(8.0)
                        .pt(4.0)
                        .pb(6.0),
                )
                .child(
                    col()
                        .key("places")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .gap(2.0)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(col().gap(2.0).children(items)),
                ),
        )
}

fn main_area(s: &State, k: &Kit) -> El {
    col()
        .key("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(match s.view {
            ViewMode::Grid => grid(s, k),
            ViewMode::List => list(s, k),
        })
}

fn empty_state(s: &State, k: &Kit) -> El {
    let t = theme(s);
    col()
        .key("empty")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .child(
            text("This folder is empty")
                .font(k.ty.ui)
                .color(t.text_secondary),
        )
}

fn entry_icon(entry: &Entry, size: f32, k: &Kit) -> El {
    let (glyph, color) = match entry.file_kind() {
        FileKind::Dir => (&FOLDER, teal()),
        FileKind::Image => (&FILE_IMAGE, k.c.text_muted),
        FileKind::Video => (&icons::VIDEO, k.c.text_muted),
        FileKind::Audio => (&icons::AUDIO, k.c.text_muted),
        FileKind::Code => (&FILE_CODE, k.c.text_muted),
        FileKind::Text | FileKind::Pdf => (&FILE_TEXT, k.c.text_muted),
        FileKind::Archive | FileKind::Other => (&FILE, k.c.text_muted),
    };
    icon(glyph, size).color(color)
}

fn grid(s: &State, k: &Kit) -> El {
    if s.entries.is_empty() {
        return empty_state(s, k);
    }
    let size = s.zoom;
    let tiles: Vec<El> = s
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| tile(s, k, index, entry, size))
        .collect();
    col()
        .key("grid-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .key("grid")
                .w_full()
                .padding(12.0)
                .gap(4.0)
                .auto_fill_columns(size + 24.0)
                .on_press(|s: &mut State| s.selected = None)
                .children(tiles),
        )
        .scroll_bar(k)
}

fn tile(s: &State, k: &Kit, index: usize, entry: &Entry, size: f32) -> El {
    let t = theme(s);
    let selected = s.selected == Some(index);
    let preview = match s.thumbs.get(&entry.path) {
        Some(image) if image.error().is_some() => el()
            .size(size, size)
            .radius(k.radius.sm)
            .fill(k.c.layer_01)
            .center()
            .child(entry_icon(entry, size * 0.42, k)),
        Some(image) => el()
            .size(size, size)
            .radius(k.radius.sm)
            .pixels_fit(image.pixels(), SurfaceFit::Fill),
        None => el()
            .size(size, size)
            .radius(k.radius.sm)
            .fill(k.c.layer_01)
            .center()
            .child(entry_icon(entry, size * 0.42, k)),
    };
    k.interactive(
        col()
            .key(format!("entry-{}", entry.path.display()))
            .role("button")
            .label(entry.name.clone())
            .focusable(true)
            .w_full()
            .padding(6.0)
            .gap(6.0)
            .items_center()
            .radius(k.radius.md)
            .fill(if selected {
                k.c.bg_accent.alpha(0.18)
            } else {
                Color::TRANSPARENT
            })
            .on_press(move |s: &mut State| s.selected = Some(index))
            .on_double_press_tx(move |s: &mut State, tx: &mut Tx| s.open_index(index, tx))
            .child(preview)
            .child(
                text(&entry.name)
                    .font(k.ty.small)
                    .color(if selected { t.text } else { t.text_secondary })
                    .align(Align::Center)
                    .w_full()
                    .max_w(size)
                    .truncate()
                    .min_w(0.0),
            ),
    )
}

fn list(s: &State, k: &Kit) -> El {
    if s.entries.is_empty() {
        return empty_state(s, k);
    }
    col()
        .key("list-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .key("rows")
                .w_full()
                .growth(GrowthSpec::default())
                .on_press(|s: &mut State| s.selected = None)
                .virtual_rows(
                    s.entries.len(),
                    ROW_HEIGHT,
                    |s: &State, i| -> Cow<'_, str> {
                        match s.entries.get(i) {
                            Some(entry) => Cow::Owned(format!("row-{}", entry.path.display())),
                            None => Cow::Owned(format!("row-{i}")),
                        }
                    },
                    |s: &State, i| entry_row(s, i),
                ),
        )
        .scroll_bar(k)
}

fn entry_row(s: &State, index: usize) -> El {
    let k = kit(s);
    let t = theme(s);
    let Some(entry) = s.entries.get(index) else {
        return el();
    };
    let selected = s.selected == Some(index);
    let size = match entry.kind {
        Kind::Dir => String::new(),
        _ => fs::human_size(entry.size),
    };
    let lead = match s.thumbs.get(&entry.path) {
        Some(image) if image.error().is_none() => el()
            .size(16.0, 16.0)
            .radius(3.0)
            .pixels_fit(image.pixels(), SurfaceFit::Fill),
        _ => entry_icon(entry, 16.0, &k),
    };
    k.interactive(
        row()
            .key(format!("row-{}", entry.path.display()))
            .role("button")
            .label(entry.name.clone())
            .focusable(true)
            .w_full()
            .h(ROW_HEIGHT)
            .px(10.0)
            .gap(10.0)
            .center_y()
            .fill(if selected {
                k.c.bg_accent.alpha(0.18)
            } else if index % 2 == 1 {
                k.c.layer_01.alpha(0.6)
            } else {
                Color::TRANSPARENT
            })
            .on_press(move |s: &mut State| s.selected = Some(index))
            .on_double_press_tx(move |s: &mut State, tx: &mut Tx| s.open_index(index, tx))
            .child(lead)
            .child(
                text(&entry.name)
                    .font(k.ty.ui_compact)
                    .color(t.text)
                    .grow(1.0)
                    .truncate()
                    .min_w(0.0),
            )
            .child(
                text(size)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .w(80.0)
                    .align(Align::End)
                    .truncate(),
            )
            .child(
                text(fs::relative_time(entry.modified))
                    .font(k.ty.small)
                    .color(k.c.text_faint)
                    .w(110.0)
                    .align(Align::End)
                    .truncate(),
            ),
    )
}

fn bottom_bar(s: &State, k: &Kit) -> El {
    let t = theme(s);
    let hidden = if s.hidden > 0 {
        format!(" ({} hidden)", s.hidden)
    } else {
        String::new()
    };
    let counts = text(format!("{} items{hidden}", s.entries.len()))
        .font(k.ty.small)
        .color(t.text_secondary);
    let free = text(match s.free {
        Some(bytes) => format!("{} free", fs::human_size(bytes)),
        None => "free space unavailable".into(),
    })
    .font(k.ty.small)
    .color(k.c.text_muted);
    let mut left = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(counts)
        .child(text("·").font(k.ty.small).color(k.c.text_faint))
        .child(free);
    if let Some(error) = &s.error {
        left = left.child(
            text(error)
                .font(k.ty.small)
                .color(k.c.danger.fg)
                .truncate()
                .min_w(0.0),
        );
    }
    let right = match s.view {
        ViewMode::Grid => row()
            .key("zoom-controls")
            .gap(8.0)
            .center_y()
            .child(icon(&icons::GRID, 14.0).color(k.c.text_faint))
            .child(
                Slider::new("zoom", s.zoom)
                    .range(MIN_ZOOM..=MAX_ZOOM)
                    .step(8.0)
                    .label("Zoom")
                    .hide_label()
                    .value_text(format!("{:.0}", s.zoom))
                    .control_size(ControlSize::Small)
                    .width(140.0)
                    .on_change(|s: &mut State, value: f32, _done: bool| s.zoom = value)
                    .build(k),
            ),
        ViewMode::List => el(),
    };
    row()
        .key("bottombar")
        .w_full()
        .h(BOTTOM_BAR_HEIGHT)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(t.card)
        .child(left)
        .child(right)
}

fn main() {
    // The window reports this id to the desktop (Wayland app_id, X11 WM_CLASS),
    // matching the installed .desktop entry.
    rune::set_app_id("io.github.MiPSR.SuperSimpleFileManager");
    rune::run(AppSpec::<State> {
        min_size: Some((640.0, 420.0)),
        // The system's own default faces, not a font this app ships.
        families: ("sans-serif", "monospace"),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        scenes: &[
            ("fixture", fixture),
            ("fixture-list", |s| {
                fixture(s);
                s.view = ViewMode::List;
            }),
            ("fixture-no-sidebar", |s| {
                fixture(s);
                s.sidebar = false;
            }),
        ],
        ..AppSpec::new(
            "Super Simple File Manager",
            (1100.0, 720.0),
            || State::at(State::start_dir()),
            view,
        )
    });
}

/// A headless snapshot scene with a small, deterministic folder tree.
fn fixture(s: &mut State) {
    let dir = std::env::temp_dir().join("ssfm-fixture");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(dir.join("Projects/rune-apps"));
    let _ = std::fs::create_dir_all(dir.join("Pictures"));
    for (name, size) in [
        ("README.md", 900),
        ("notes.txt", 2400),
        ("main.rs", 1400),
        ("song.mp3", 5_000_000),
        ("archive.zip", 1_200_000),
    ] {
        let _ = std::fs::write(dir.join(name), "x".repeat(size));
    }
    let _ = std::fs::write(dir.join(".hidden-file"), "secret");
    let _ = std::fs::write(dir.join("Projects/rune-apps/app.rune"), "ui");
    if let Ok(svg) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ssfm.svg")) {
        let _ = std::fs::write(dir.join("logo.svg"), &svg);
        let _ = std::fs::write(dir.join("Pictures/logo.svg"), svg);
    }
    s.sidebar = true;
    s.view = ViewMode::Grid;
    s.load(dir.clone());
    s.history = vec![dir.clone()];
    s.hist = 0;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    s.places = Places {
        items: vec![
            places::Place {
                name: "Home".into(),
                path: home.clone(),
            },
            places::Place {
                name: "Documents".into(),
                path: home.join("Documents"),
            },
            places::Place {
                name: "Downloads".into(),
                path: home.join("Downloads"),
            },
            places::Place {
                name: "Pictures".into(),
                path: home.join("Pictures"),
            },
            places::Place {
                name: "Fixture".into(),
                path: dir.join("Projects"),
            },
        ],
    };
    if s.cache.is_none() {
        s.cache = Some(Arc::new(ImageCache::new(Arc::new(|| {}))));
    }
    s.thumbs.clear();
    s.request_thumbs();
    for image in s.thumbs.values() {
        let _ = image.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn fixture_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ssfm-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("b.txt"), "bb").unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::fs::write(dir.join(".dot"), "d").unwrap();
        dir
    }

    fn state_at(dir: &Path) -> State {
        let mut state = State::at(dir.to_path_buf());
        state.places = Places::default();
        state
    }

    #[test]
    fn lists_directories_first_and_counts_hidden() {
        let dir = fixture_dir("listing");
        let state = state_at(&dir);
        let names: Vec<_> = state.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["sub", "a.txt", "b.txt"]);
        assert_eq!(state.hidden, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn showing_hidden_files_adds_them() {
        let dir = fixture_dir("hidden");
        let mut state = state_at(&dir);
        state.toggle_hidden();
        assert!(state.show_hidden);
        assert!(state.entries.iter().any(|e| e.name == ".dot"));
        assert_eq!(state.hidden, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn navigation_fills_and_walks_the_history() {
        let dir = fixture_dir("history");
        let sub = dir.join("sub");
        let mut state = state_at(&dir);
        state.navigate(sub.clone());
        assert_eq!(state.cwd, sub);
        assert_eq!(state.history.len(), 2);
        assert_eq!(state.hist, 1);
        state.back();
        assert_eq!(state.cwd, dir);
        assert_eq!(state.hist, 0);
        state.forward();
        assert_eq!(state.cwd, sub);
        assert_eq!(state.hist, 1);
        // A new navigation from mid-history drops the forward entries.
        state.back();
        state.navigate(dir.join("sub"));
        assert_eq!(state.history.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_path_keeps_the_current_folder_and_reports_an_error() {
        let dir = fixture_dir("bad-path");
        let mut state = state_at(&dir);
        state.navigate(dir.join("missing"));
        assert_eq!(state.cwd, dir);
        assert!(
            state
                .error
                .as_deref()
                .unwrap_or("")
                .contains("not a folder")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn runtime_of(state: State) -> Runtime<State> {
        Runtime::new(state, view, (1100.0, 720.0), Env::new(true, 1.0))
    }

    #[test]
    fn grid_view_mounts_entries_and_the_bottom_bar() {
        let dir = fixture_dir("grid-view");
        let mut rt = runtime_of(state_at(&dir));
        rt.frame(0.0);
        assert!(rt.find("grid").is_some());
        assert!(
            rt.find(&format!("entry-{}", dir.join("a.txt").display()))
                .is_some()
        );
        assert!(
            rt.find("zoom").is_some(),
            "the zoom slider shows in icon mode"
        );
        assert!(rt.find("bottombar").is_some());
        // The window splits into a 48 pt toolbar, a 200 pt places panel and a
        // 36 pt status bar pinned to the bottom edge.
        let (top, _) = rt.presented("topbar").unwrap();
        assert_eq!(top[3], TOP_BAR_HEIGHT);
        let (side, _) = rt.presented("sidebar").unwrap();
        assert_eq!(side[2], SIDEBAR_WIDTH);
        let (bottom, _) = rt.presented("bottombar").unwrap();
        assert_eq!(bottom[3], BOTTOM_BAR_HEIGHT);
        assert_eq!(bottom[1] + bottom[3], 720.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_view_mounts_rows_and_hides_the_zoom_slider() {
        let dir = fixture_dir("list-view");
        let mut state = state_at(&dir);
        state.view = ViewMode::List;
        let mut rt = runtime_of(state);
        rt.frame(0.0);
        assert!(rt.find("rows").is_some());
        assert!(
            rt.find(&format!("row-{}", dir.join("a.txt").display()))
                .is_some()
        );
        assert!(rt.find("zoom").is_none(), "no zoom slider in list mode");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_can_be_hidden_and_shown() {
        let dir = fixture_dir("sidebar");
        let mut rt = runtime_of(state_at(&dir));
        rt.frame(0.0);
        assert!(rt.find("sidebar").is_some());
        rt.update(|s: &mut State, _| s.sidebar = false);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("sidebar").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pointer_selects_and_double_press_enters_a_folder() {
        let dir = fixture_dir("pointer");
        let sub = dir.join("sub");
        let mut rt = runtime_of(state_at(&dir));
        rt.frame(0.0);
        let (x, y) = rt
            .find(&format!("entry-{}", sub.display()))
            .expect("the folder tile is mounted");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.selected, Some(0), "directories sort first");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.cwd, sub, "a double press enters the folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ctrl_h_toggles_hidden_files() {
        let dir = fixture_dir("ctrl-h");
        let mut rt = runtime_of(state_at(&dir));
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        assert!(!rt.state.show_hidden);
        rt.key(KeyEvent {
            key: Key::Command('h'),
            mods: rune::Mods {
                cmd: true,
                ctrl: true,
                ..Default::default()
            },
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.show_hidden);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_narrow_window_keeps_both_bars_and_the_zoom_slider_inside() {
        let dir = fixture_dir("narrow");
        let mut rt = Runtime::new(state_at(&dir), view, (640.0, 420.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let (top, _) = rt.presented("topbar").unwrap();
        assert!(top[0] >= 0.0 && top[0] + top[2] <= 640.0);
        let (bottom, _) = rt.presented("bottombar").unwrap();
        assert_eq!(bottom[1] + bottom[3], 420.0);
        let (zoom, _) = rt.presented("zoom").unwrap();
        assert!(
            zoom[0] + zoom[2] <= 640.0,
            "the zoom slider stays in the bar"
        );
        let (side, _) = rt.presented("sidebar").unwrap();
        assert_eq!(side[2], SIDEBAR_WIDTH);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
