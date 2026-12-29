//! Pictures of the whole website: its folders as a tree, and its pages as a map of links with
//! their names. The panel on the right has a large button for each; it opens a window of its own
//! that works by itself, with its own choice of picture, search, zoom and details of the page chosen.

use crate::app::{Action, App};
use crate::i18n::{fill, number, tr};
use crate::theme;
use crate::views;
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use spidercraft_store::{Class, Content, Leave, SiteMap};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The pictures to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Folders,
    Links,
}

impl Picture {
    pub const ALL: [Picture; 2] = [Picture::Folders, Picture::Links];

    pub fn name(self) -> &'static str {
        match self {
            Picture::Folders => tr("Folder tree"),
            Picture::Links => tr("Link map"),
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Picture::Folders => tr(
                "The website's folders as a tree. The size of a dot tells how many addresses it holds, its color how the worst of them answered.",
            ),
            Picture::Links => tr(
                "Every page as a dot and every link as a line. Pages that are linked to often are larger; the start address has a ring.",
            ),
        }
    }
}

/// Most pages on the link map; the ones closest to the start address are kept.
const MAX_DOTS: usize = 800;
/// Most folders under one folder; the rest are counted together.
const MAX_CHILDREN: usize = 12;
/// Folders deeper than this are counted but not drawn.
const MAX_LEVELS: usize = 6;
/// Rounds of the layout of the link map before it stands still.
const STEPS: u32 = 260;
/// How far in and out the pictures go.
const ZOOM: std::ops::RangeInclusive<f32> = 0.2..=80.0;
/// Longest name written beside a dot.
const NAME_CHARS: usize = 36;
/// The distance the link map's layout aims for between two linked pages, in its own units.
const SPACE: f32 = 60.0;

/// Everything about the pictures, shared by the panel and the window, which draws by itself.
pub struct Pictures {
    /// Chosen in the panel; the window shows the link map until one is.
    picture: Option<Picture>,
    /// The window of its own is open.
    window: bool,
    map: Option<Arc<SiteMap>>,
    graph: Option<Graph>,
    tree: Option<Tree>,
    /// The panel's and the window's zoom and position.
    cameras: [Camera; 2],
    /// The scale of each at zoom 1, from the last drawing.
    bases: [f32; 2],
    /// Names beside the dots.
    names: bool,
    /// Text to look for among the pages, in the window.
    find: String,
    /// The page chosen in the window, by its place in the link map.
    chosen: Option<usize>,
    /// Pages to show in the main window's list.
    show: Vec<String>,
    /// The dot on the link map being moved by hand.
    dragging: Option<usize>,
    /// The folder tree grows downwards instead of to the right.
    vertical: bool,
    /// How the link map was last drawn in the window.
    drawn: Option<Fit>,
    /// Links the link map leaves out. At first only ordinary links are drawn.
    leave: Leave,
    /// What was left out when the link map was last built.
    built_with: Leave,
}

/// At first the link map has only ordinary links between pages.
fn only_links() -> Leave {
    Leave::KINDS
        .iter()
        .filter(|k| **k != "hyperlink")
        .fold(Leave::default(), |l, k| l.without_kind(k))
}

impl Default for Pictures {
    fn default() -> Self {
        Pictures {
            picture: None,
            window: false,
            map: None,
            graph: None,
            tree: None,
            cameras: [Camera::default(); 2],
            bases: [1.0; 2],
            names: true,
            find: String::new(),
            chosen: None,
            show: Vec::new(),
            dragging: None,
            vertical: false,
            drawn: None,
            leave: only_links(),
            built_with: only_links(),
        }
    }
}

/// The app's handle on the pictures.
#[derive(Default)]
pub struct State {
    shared: Arc<Mutex<Pictures>>,
}

impl State {
    fn lock(&self) -> MutexGuard<'_, Pictures> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn picture(&self) -> Option<Picture> {
        self.lock().picture
    }

    pub fn window(&self) -> bool {
        self.lock().window
    }

    pub fn close_window(&self) {
        self.lock().window = false;
    }

    /// How far the window's picture is zoomed in.
    pub fn zoom(&self) -> f32 {
        self.lock().cameras[1].zoom
    }

    /// The link map stands still.
    pub fn settled(&self) -> bool {
        self.lock().graph.as_ref().is_none_or(|g| g.steps >= STEPS)
    }

    /// The address of the page chosen in the window.
    pub fn chosen(&self) -> Option<String> {
        let p = self.lock();
        Some(p.graph.as_ref()?.urls[p.chosen?].clone())
    }

    /// The folder tree grows downwards.
    pub fn vertical(&self) -> bool {
        self.lock().vertical
    }

    /// The links the link map leaves out, and how many lines it draws.
    pub fn left_out(&self) -> (Leave, Option<usize>) {
        let p = self.lock();
        (p.leave, p.graph.as_ref().map(|g| g.edges.len()))
    }

    /// Where a page's dot was last drawn in the window, and whether it was moved by hand.
    pub fn dot(&self, url: &str) -> Option<(Pos2, bool)> {
        let p = self.lock();
        let g = p.graph.as_ref()?;
        let i = g.urls.iter().position(|u| u == url)?;
        Some((p.drawn?.on_screen(g.pos[i]), g.pinned[i]))
    }

    /// The name written beside a page on the link map, if it is there.
    pub fn name_of(&self, url: &str) -> Option<String> {
        let p = self.lock();
        let g = p.graph.as_ref()?;
        let i = g.urls.iter().position(|u| u == url)?;
        Some(g.names[i].clone())
    }
}

impl Pictures {
    /// Build the pictures again when the addresses have changed.
    fn keep(&mut self, map: &Arc<SiteMap>) {
        if self.map.as_ref().is_some_and(|m| Arc::ptr_eq(m, map)) && self.built_with == self.leave {
            return;
        }
        let old = self.graph.take();
        let chosen = self.chosen.and_then(|i| old.as_ref().map(|g| g.ids[i]));
        let graph = Graph::new(map, old.as_ref(), &self.leave);
        self.built_with = self.leave;
        self.chosen = chosen.and_then(|id| graph.ids.iter().position(|x| *x == id));
        self.graph = Some(graph);
        self.tree = Some(Tree::new(map));
        self.map = Some(map.clone());
    }
}

#[derive(Clone, Copy)]
struct Camera {
    zoom: f32,
    pan: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

impl Camera {
    /// Zoom by a factor, keeping the point `at` (from the middle of the picture) where it is.
    fn zoom_by(&mut self, factor: f32, at: Vec2) {
        let old = self.zoom;
        self.zoom = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        self.pan -= (at - self.pan) * (self.zoom / old - 1.0);
    }
}

/// How bad an answer is, for the colour of a folder: the worst of its addresses.
fn severity(c: Class) -> u8 {
    match c {
        Class::Ok => 0,
        Class::Blocked => 1,
        Class::Redirect => 2,
        Class::NoResponse => 3,
        Class::ClientError => 4,
        Class::ServerError => 5,
    }
}

/// A short name for a page: its title, or else the last part of its address.
fn page_name(url: &str, title: Option<&str>) -> String {
    let name = match title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.to_string(),
        None => {
            let path = url::Url::parse(url)
                .map(|u| u.path().to_string())
                .unwrap_or_default();
            let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            if last.is_empty() {
                "/".into()
            } else {
                last.to_string()
            }
        }
    };
    match name.char_indices().nth(NAME_CHARS) {
        Some((i, _)) => format!("{}…", name[..i].trim_end()),
        None => name,
    }
}

// ---------------------------------------------------------------------------------------------
// The link map.

struct Graph {
    ids: Vec<i64>,
    urls: Vec<String>,
    names: Vec<String>,
    classes: Vec<Class>,
    depths: Vec<u32>,
    links_in: Vec<u32>,
    links_out: Vec<u32>,
    edges: Vec<(usize, usize)>,
    pos: Vec<Vec2>,
    /// Dots moved by hand, which the layout leaves where they are.
    pinned: Vec<bool>,
    /// How heavy each dot is in the layout: pages with many links push others further away and
    /// are pulled less, so that the pages around them get room.
    mass: Vec<f32>,
    /// The part of the layout the picture fits to. It follows the layout while it settles, and
    /// then stays, so that the picture doesn't jump when a dot is moved.
    view: Rect,
    /// A dot has been moved by hand since the picture was last fitted.
    moved: bool,
    steps: u32,
}

impl Graph {
    fn new(map: &SiteMap, old: Option<&Graph>, leave: &Leave) -> Graph {
        // The links that are not left out, each pair of pages once.
        let pairs: Vec<(i64, i64)> = map
            .edges
            .iter()
            .filter(|e| leave.keeps_link(&e.kind, e.position.as_deref()))
            .map(|e| (e.source, e.target))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        // Pages, and addresses that pages link to; other files are left out.
        let linked: HashSet<i64> = pairs.iter().map(|(_, b)| *b).collect();
        let mut kept: Vec<_> = map
            .nodes
            .iter()
            .filter(|n| n.content == Content::Page || linked.contains(&n.id))
            .collect();
        kept.sort_by_key(|n| (n.depth.unwrap_or(u32::MAX), n.id));
        kept.truncate(MAX_DOTS);
        let place: HashMap<i64, usize> = kept.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let edges: Vec<(usize, usize)> = pairs
            .iter()
            .filter_map(|(a, b)| Some((*place.get(a)?, *place.get(b)?)))
            .collect();
        let mut links_in = vec![0; kept.len()];
        let mut links_out = vec![0; kept.len()];
        for (a, b) in &edges {
            links_in[*b] += 1;
            links_out[*a] += 1;
        }
        let before: HashMap<i64, (Vec2, bool)> = old
            .map(|g| {
                let kept = g.pos.iter().copied().zip(g.pinned.iter().copied());
                g.ids.iter().copied().zip(kept).collect()
            })
            .unwrap_or_default();
        let (pos, pinned): (Vec<Vec2>, Vec<bool>) = kept
            .iter()
            .enumerate()
            .map(|(i, n)| {
                before.get(&n.id).copied().unwrap_or_else(|| {
                    // Rings by depth, spread with the golden angle, so that the start is even.
                    let r = SPACE * 1.5 * (n.depth.unwrap_or(6).min(12) as f32 + 1.0);
                    let a = i as f32 * 2.399_963;
                    (vec2(r * a.cos(), r * a.sin()), false)
                })
            })
            .unzip();
        let steps = if old.is_some() && before.len() * 10 >= kept.len() * 9 {
            STEPS - 60
        } else {
            0
        };
        let mass = links_in
            .iter()
            .zip(&links_out)
            .map(|(a, b)| 1.0 + (1.0 + (a + b) as f32).ln())
            .collect();
        let mut graph = Graph {
            ids: kept.iter().map(|n| n.id).collect(),
            urls: kept.iter().map(|n| n.url.clone()).collect(),
            names: kept
                .iter()
                .map(|n| page_name(&n.url, n.title.as_deref()))
                .collect(),
            classes: kept.iter().map(|n| n.class).collect(),
            depths: kept.iter().map(|n| n.depth.unwrap_or(u32::MAX)).collect(),
            links_in,
            links_out,
            edges,
            pos,
            pinned,
            mass,
            view: Rect::NOTHING,
            moved: old.is_some_and(|g| g.moved),
            steps,
        };
        graph.view = match old {
            Some(g) if g.moved => g.view,
            _ => graph.bounds(),
        };
        graph
    }

    /// One round of the layout: dots push each other away, the heavy ones harder, and links pull
    /// them together, the heavy ones less. Dots moved by hand stay where they are.
    fn step(&mut self) {
        let n = self.pos.len();
        let k = SPACE;
        let heat = k * 1.3 * (1.0 - self.steps as f32 / STEPS as f32) + 1.0;
        let mut moved = vec![Vec2::ZERO; n];
        for i in 0..n {
            for j in i + 1..n {
                let d = self.pos[i] - self.pos[j];
                let push = d * (k * k * self.mass[i] * self.mass[j] / d.length_sq().max(1.0));
                moved[i] += push;
                moved[j] -= push;
            }
        }
        for &(a, b) in &self.edges {
            let d = self.pos[a] - self.pos[b];
            let pull = d * (d.length() / k / (self.mass[a] * self.mass[b]).sqrt());
            moved[a] -= pull;
            moved[b] += pull;
        }
        for i in 0..n {
            if self.pinned[i] {
                continue;
            }
            // A pull to the middle keeps loose pages near.
            let m = moved[i] - self.pos[i] * 0.015 * self.mass[i];
            let length = m.length();
            if length > 0.0 {
                self.pos[i] += m / length * length.min(heat);
            }
        }
        self.steps += 1;
    }

    /// Run the layout for a moment. Returns true while it still moves. While it settles by
    /// itself, the picture follows it.
    fn settle(&mut self, budget: Duration) -> bool {
        let started = Instant::now();
        while self.steps < STEPS && started.elapsed() < budget {
            self.step();
        }
        if !self.moved {
            self.view = self.bounds();
        }
        self.steps < STEPS
    }

    /// Move a dot by hand. It stays where it is put.
    fn drag(&mut self, i: usize, by: Vec2) {
        self.pos[i] += by;
        self.pinned[i] = true;
        self.moved = true;
    }

    /// Fit the picture to the whole layout again.
    fn refit(&mut self) {
        self.moved = false;
        self.view = self.bounds();
    }

    fn bounds(&self) -> Rect {
        let mut r = Rect::NOTHING;
        for p in &self.pos {
            r.extend_with(p.to_pos2());
        }
        r
    }

    /// Pages whose name or address contains the text.
    fn matches(&self, find: &str) -> Vec<usize> {
        let find = find.trim().to_lowercase();
        if find.is_empty() {
            return Vec::new();
        }
        (0..self.urls.len())
            .filter(|i| {
                self.names[*i].to_lowercase().contains(&find)
                    || self.urls[*i].to_lowercase().contains(&find)
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// The folder tree.

struct Folder {
    name: String,
    path: String,
    count: u32,
    worst: Class,
    children: Vec<usize>,
    /// Folders not drawn under this one, and their addresses.
    more: (u32, u32),
    at: Vec2,
    placed: bool,
}

impl Folder {
    fn new(name: String, path: String) -> Folder {
        Folder {
            name,
            path,
            count: 0,
            worst: Class::Ok,
            children: Vec::new(),
            more: (0, 0),
            at: Vec2::ZERO,
            placed: false,
        }
    }
}

struct Tree {
    folders: Vec<Folder>,
    /// Where each label of "more" goes, and its text.
    more: Vec<(Vec2, String)>,
}

impl Tree {
    fn new(map: &SiteMap) -> Tree {
        let mut folders = vec![Folder::new(String::new(), "/".into())];
        let mut by_path: HashMap<String, usize> = HashMap::new();
        let mut kids: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for n in &map.nodes {
            let Ok(url) = url::Url::parse(&n.url) else {
                continue;
            };
            if folders[0].name.is_empty() {
                folders[0].name = match (url.host_str(), url.port()) {
                    (Some(h), Some(p)) => format!("{h}:{p}"),
                    (Some(h), None) => h.to_string(),
                    _ => "/".into(),
                };
            }
            let parts: Vec<&str> = url.path().split('/').filter(|s| !s.is_empty()).collect();
            // The last part is a page, unless the address ends with a slash.
            let folder_parts = if url.path().ends_with('/') {
                parts.len()
            } else {
                parts.len().saturating_sub(1)
            };
            let mut at = 0;
            note(&mut folders[0], n.class);
            let mut path = String::from("/");
            for part in &parts[..folder_parts] {
                path.push_str(part);
                path.push('/');
                at = match by_path.get(&path) {
                    Some(i) => *i,
                    None => {
                        folders.push(Folder::new((*part).to_string(), path.clone()));
                        let i = folders.len() - 1;
                        by_path.insert(path.clone(), i);
                        kids.entry(at).or_default().push(i);
                        i
                    }
                };
                note(&mut folders[at], n.class);
            }
        }
        // The largest folders first; the rest are counted together.
        for (parent, mut list) in kids {
            list.sort_by_key(|i| {
                (
                    std::cmp::Reverse(folders[*i].count),
                    folders[*i].name.clone(),
                )
            });
            let shown: Vec<usize> = list.iter().copied().take(MAX_CHILDREN).collect();
            let hidden = &list[shown.len()..];
            folders[parent].more = (
                hidden.len() as u32,
                hidden.iter().map(|i| folders[*i].count).sum(),
            );
            folders[parent].children = shown;
        }
        let mut tree = Tree {
            folders,
            more: Vec::new(),
        };
        let mut row = 0.0;
        tree.place(0, 0, &mut row);
        tree
    }

    /// Lay out a folder and those under it: one row for each folder at the end of a branch. The
    /// places are in levels and rows; `point` turns them into a picture that grows to the right
    /// or downwards.
    fn place(&mut self, i: usize, level: usize, row: &mut f32) -> f32 {
        let x = level as f32;
        let children = if level + 1 >= MAX_LEVELS {
            Vec::new()
        } else {
            self.folders[i].children.clone()
        };
        let mut ys: Vec<f32> = children
            .iter()
            .map(|c| self.place(*c, level + 1, row))
            .collect();
        let (more, addresses) = self.folders[i].more;
        let deeper = level + 1 >= MAX_LEVELS && !self.folders[i].children.is_empty();
        if more > 0 || deeper {
            let text = if deeper {
                "…".to_string()
            } else {
                fill(
                    tr("+{n} more ({addresses})"),
                    &[
                        ("n", &number(more as u64)),
                        ("addresses", &number(addresses as u64)),
                    ],
                )
            };
            let y = *row;
            *row += 1.0;
            self.more.push((vec2(x + 1.0, y), text));
            ys.push(y);
        }
        let y = if ys.is_empty() {
            let y = *row;
            *row += 1.0;
            y
        } else {
            (ys[0] + ys[ys.len() - 1]) / 2.0
        };
        self.folders[i].at = vec2(x, y);
        self.folders[i].placed = true;
        y
    }

    /// Where a place of levels and rows goes in the picture: levels to the right and rows down,
    /// or, when the tree grows downwards, levels down and rows to the right.
    fn point(at: Vec2, vertical: bool) -> Vec2 {
        if vertical {
            vec2(at.y * TREE_SIDEWAYS, at.x * TREE_DOWN)
        } else {
            vec2(at.x * 190.0, at.y * 24.0)
        }
    }

    fn bounds(&self, vertical: bool) -> Rect {
        let mut r = Rect::NOTHING;
        for f in self.folders.iter().filter(|f| f.placed) {
            r.extend_with(Tree::point(f.at, vertical).to_pos2());
        }
        for (at, _) in &self.more {
            r.extend_with(Tree::point(*at, vertical).to_pos2());
        }
        if vertical {
            // Room for the names below, which are centred under their dots.
            r.min.x -= TREE_SIDEWAYS / 2.0;
            r.max.x += TREE_SIDEWAYS / 2.0;
            r.max.y += 36.0;
        } else {
            // Room for the names to the right.
            r.max.x += 150.0;
        }
        r
    }
}

/// The room between two folders side by side, and between two levels, in a tree that grows
/// downwards: the names are written under the dots, so they need the room across.
const TREE_SIDEWAYS: f32 = 120.0;
const TREE_DOWN: f32 = 96.0;

fn note(f: &mut Folder, c: Class) {
    f.count += 1;
    if severity(c) > severity(f.worst) {
        f.worst = c;
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing.

/// From the picture's own units to the screen.
#[derive(Clone, Copy)]
struct Fit {
    middle: Pos2,
    centre: Pos2,
    scale: f32,
}

impl Fit {
    fn new(area: Rect, bounds: Rect, camera: Camera) -> Fit {
        let size = bounds.size().max(vec2(1.0, 1.0));
        let room = area.shrink(24.0).size();
        let scale = (room.x / size.x).min(room.y / size.y).min(2.5) * camera.zoom;
        Fit {
            middle: bounds.center(),
            centre: area.center() + camera.pan,
            scale,
        }
    }

    fn on_screen(&self, p: Vec2) -> Pos2 {
        self.centre + (p.to_pos2() - self.middle) * self.scale
    }
}

/// Zoom with the wheel or a pinch, move by dragging unless a dot is being moved, and go back
/// with a double click.
fn steer(ui: &Ui, response: &egui::Response, camera: &mut Camera, pan: bool) {
    if response.hovered() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = pinch * (scroll * 0.008).exp();
        if (factor - 1.0).abs() > 1e-4 {
            let at = response
                .hover_pos()
                .map_or(Vec2::ZERO, |p| p - response.rect.center());
            camera.zoom_by(factor, at);
        }
    }
    if pan && response.dragged() {
        camera.pan += response.drag_delta();
    }
    if response.double_clicked() {
        *camera = Camera::default();
    }
}

/// The radius of a page's dot on the screen. Pages with many links are larger, but no dot gets
/// so large that it covers its neighbours, and zooming in makes the dots only a little larger, so
/// that zooming in spreads them out.
fn dot_radius(links_in: u32, zoom: f32) -> f32 {
    (2.5 + 1.4 * (1.0 + links_in as f32).ln()).min(10.0) * zoom.powf(0.3).clamp(0.85, 2.0)
}

impl Graph {
    /// The page whose dot is at a point on the screen, or nearest to it.
    fn hit(&self, fit: &Fit, zoom: f32, at: Pos2) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for i in 0..self.pos.len() {
            let d = fit.on_screen(self.pos[i]).distance(at);
            if d <= dot_radius(self.links_in[i], zoom) + 5.0 && best.is_none_or(|(_, b)| d < b) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    }
}

/// A name with a soft background, so that it can be read over the lines.
fn name_tag(
    painter: &egui::Painter,
    galley: Arc<egui::Galley>,
    at: Pos2,
    back: Color32,
    color: Color32,
) -> Rect {
    let rect = Rect::from_min_size(at, galley.size()).expand2(vec2(3.0, 1.0));
    painter.rect_filled(rect, 3, back);
    painter.galley(at, galley, color);
    rect
}

/// Draw the chosen picture in this space. `surface` is 0 for the panel and 1 for the window.
/// Returns the page clicked on the link map.
fn draw(
    ui: &mut Ui,
    s: &mut Pictures,
    picture: Picture,
    surface: usize,
    size: Vec2,
) -> Option<usize> {
    let p = theme::palette(ui);
    let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let name = picture.name();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    painter.rect_filled(response.rect, 6, p.sheet);
    painter.rect_stroke(
        response.rect,
        6,
        Stroke::new(1.0, p.line),
        egui::StrokeKind::Inside,
    );
    let mut camera = s.cameras[surface];
    // A drag that starts on a dot moves the dot; anywhere else it moves the picture.
    if picture == Picture::Links && response.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        s.dragging =
            s.graph.as_ref().zip(origin).and_then(|(g, at)| {
                g.hit(&Fit::new(response.rect, g.view, camera), camera.zoom, at)
            });
    }
    steer(ui, &response, &mut camera, s.dragging.is_none());
    if response.double_clicked()
        && let Some(g) = s.graph.as_mut()
    {
        g.refit();
    }
    s.cameras[surface] = camera;
    let painter = painter.with_clip_rect(response.rect.shrink(1.0));
    let pointer = response.hover_pos();
    let back = p.sheet.gamma_multiply(0.85);
    match picture {
        Picture::Links => {
            let names = s.names;
            let find = if surface == 1 {
                s.find.clone()
            } else {
                String::new()
            };
            let chosen = if surface == 1 { s.chosen } else { None };
            let g = s.graph.as_mut()?;
            if g.settle(Duration::from_millis(6)) {
                ui.ctx().request_repaint();
            }
            if g.pos.is_empty() {
                return None;
            }
            let fit = Fit::new(response.rect, g.view, camera);
            s.bases[surface] = fit.scale / camera.zoom;
            if surface == 1 {
                s.drawn = Some(fit);
            }
            if let Some(i) = s.dragging.filter(|i| *i < g.pos.len()) {
                // Only the dot moves: when the others followed, a page linked from every
                // page took the whole map with it.
                if response.dragged() {
                    g.drag(i, response.drag_delta() / fit.scale);
                } else {
                    s.dragging = None;
                }
            }
            let dragging = s.dragging;
            let g = &*g;
            let found = g.matches(&find);
            let searching = !find.trim().is_empty();
            // The chosen page and those it links to or from stand out.
            let near: HashSet<usize> = chosen
                .map(|c| {
                    g.edges
                        .iter()
                        .filter_map(|&(a, b)| (a == c).then_some(b).or((b == c).then_some(a)))
                        .chain([c])
                        .collect()
                })
                .unwrap_or_default();
            let quiet = searching || chosen.is_some();
            // Many links make a grey mist; each is fainter then.
            let thin = (300.0 / g.edges.len().max(1) as f32)
                .sqrt()
                .clamp(0.25, 1.0);
            let faint = if quiet { 0.15 } else { 0.35 } * thin;
            let edge = Stroke::new(0.7, p.muted.gamma_multiply(faint));
            let strong = Stroke::new(1.4, p.accent.gamma_multiply(0.8));
            for &(a, b) in &g.edges {
                let line = if chosen.is_some_and(|c| a == c || b == c) {
                    strong
                } else {
                    edge
                };
                painter.line_segment([fit.on_screen(g.pos[a]), fit.on_screen(g.pos[b])], line);
            }
            let radius = |i: usize| dot_radius(g.links_in[i], camera.zoom);
            let nearest = match (dragging, pointer) {
                (Some(i), _) => Some(i),
                (None, Some(at)) => g.hit(&fit, camera.zoom, at),
                (None, None) => None,
            };
            let lit = |i: usize| {
                (!searching || found.contains(&i)) && (chosen.is_none() || near.contains(&i))
            };
            // Where the dots are on the screen, so that no name covers one.
            let mut dots: Vec<(usize, Rect)> = Vec::new();
            let seen = response.rect.expand(40.0);
            for i in 0..g.pos.len() {
                let at = fit.on_screen(g.pos[i]);
                let r = radius(i);
                let color = theme::class_color(&p, g.classes[i]);
                let color = if lit(i) {
                    color
                } else {
                    color.gamma_multiply(0.25)
                };
                painter.circle_filled(at, r, color);
                if g.depths[i] == 0 {
                    painter.circle_stroke(at, r + 3.0, Stroke::new(1.5, p.text));
                }
                if g.pinned[i] {
                    painter.circle_stroke(
                        at,
                        r + 1.5,
                        Stroke::new(1.0, p.text.gamma_multiply(0.6)),
                    );
                }
                if searching && found.contains(&i) {
                    painter.circle_stroke(at, r + 2.5, Stroke::new(2.0, p.accent));
                }
                if seen.contains(at) {
                    dots.push((i, Rect::from_center_size(at, Vec2::splat(2.0 * r + 2.0))));
                }
            }
            if let Some(c) = chosen {
                painter.circle_stroke(
                    fit.on_screen(g.pos[c]),
                    radius(c) + 3.0,
                    Stroke::new(2.5, p.accent),
                );
            }
            // Names: the most linked pages first, each only where it covers neither another
            // name nor a dot, with a little air around it.
            if names {
                let size = (11.5 * camera.zoom.powf(0.15)).clamp(10.0, 14.0);
                let font = FontId::proportional(size);
                let first =
                    |i: usize| chosen == Some(i) || nearest == Some(i) || found.contains(&i);
                let mut order: Vec<usize> = dots.iter().map(|(i, _)| *i).collect();
                order.sort_by_key(|i| {
                    (
                        !first(*i),
                        !near.contains(i),
                        std::cmp::Reverse(g.links_in[*i]),
                        g.depths[*i],
                    )
                });
                let mut taken: Vec<Rect> = Vec::new();
                for i in order {
                    let at = fit.on_screen(g.pos[i]);
                    if !response.rect.contains(at) || (!lit(i) && chosen != Some(i)) {
                        continue;
                    }
                    let color = if lit(i) { p.text } else { p.muted };
                    let galley = painter.layout_no_wrap(g.names[i].clone(), font.clone(), color);
                    let r = radius(i);
                    let top = at + vec2(r + 5.0, -galley.size().y / 2.0);
                    let rect = Rect::from_min_size(top, galley.size()).expand2(vec2(3.0, 1.0));
                    let air = rect.expand(3.0);
                    if taken.iter().any(|t| t.intersects(air)) {
                        continue;
                    }
                    let covers = dots.iter().any(|(j, d)| *j != i && d.intersects(rect));
                    if covers && !first(i) {
                        continue;
                    }
                    taken.push(name_tag(&painter, galley, top, back, color));
                }
            }
            let mut clicked = None;
            if let Some(i) = nearest {
                let at = fit.on_screen(g.pos[i]);
                painter.circle_stroke(at, radius(i) + 2.0, Stroke::new(2.0, p.accent));
                if dragging.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    return None;
                }
                let (url, name, class, depth, links_in, links_out) = (
                    g.urls[i].clone(),
                    g.names[i].clone(),
                    g.classes[i],
                    g.depths[i],
                    g.links_in[i],
                    g.links_out[i],
                );
                if response.clicked() {
                    clicked = Some(i);
                }
                response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_ui_at_pointer(|ui| {
                        ui.label(theme::strong(name));
                        ui.label(theme::muted(ui, views::shorten(&url)));
                        ui.label(views::class_name(class));
                        ui.label(fill(
                            tr("Clicks from the start: {n}"),
                            &[("n", &depth.to_string())],
                        ));
                        ui.label(fill(
                            tr("Links in: {n} · out: {out}"),
                            &[
                                ("n", &number(links_in as u64)),
                                ("out", &number(links_out as u64)),
                            ],
                        ));
                    });
            }
            clicked
        }
        Picture::Folders => {
            let vertical = s.vertical;
            let t = s.tree.as_ref()?;
            if t.folders[0].count == 0 {
                return None;
            }
            let fit = Fit::new(response.rect, t.bounds(vertical), camera);
            let spot = |at: Vec2| fit.on_screen(Tree::point(at, vertical));
            let line = Stroke::new(1.0, p.line);
            let most = t.folders[0].count.max(1) as f32;
            let grow = fit.scale.sqrt().clamp(0.5, 3.0);
            let radius = |f: &Folder| (3.0 + 9.0 * (f.count as f32 / most).sqrt()) * grow;
            for f in t.folders.iter().filter(|f| f.placed) {
                for c in &f.children {
                    let child = &t.folders[*c];
                    if child.placed {
                        curve(&painter, spot(f.at), spot(child.at), line, vertical);
                    }
                }
            }
            let font = FontId::proportional((11.5 * fit.scale.powf(0.15)).clamp(9.0, 15.0));
            // Downwards, the names are written under the dots, as wide as the room between them.
            let across = TREE_SIDEWAYS * fit.scale - 8.0;
            let labels = s.names && fit.scale >= 0.3 && (!vertical || across >= 40.0);
            let mut hovered = None;
            for (i, f) in t.folders.iter().enumerate().filter(|(_, f)| f.placed) {
                let at = spot(f.at);
                let r = radius(f);
                painter.circle_filled(at, r, theme::class_color(&p, f.worst));
                if labels {
                    let text = format!("{} ({})", f.name, number(f.count as u64));
                    if vertical {
                        let galley = painter.layout(text, font.clone(), p.text, across);
                        let top = at + vec2(-galley.size().x / 2.0, r + 4.0);
                        name_tag(&painter, galley, top, back, p.text);
                    } else {
                        let galley = painter.layout_no_wrap(text, font.clone(), p.text);
                        let top = at + vec2(r + 5.0, -galley.size().y / 2.0);
                        name_tag(&painter, galley, top, back, p.text);
                    }
                }
                if pointer.is_some_and(|ptr| at.distance(ptr) <= r + 5.0) {
                    hovered = Some(i);
                }
            }
            if labels {
                let align = if vertical {
                    Align2::CENTER_CENTER
                } else {
                    Align2::LEFT_CENTER
                };
                for (at, text) in &t.more {
                    painter.text(spot(*at), align, text, font.clone(), p.muted);
                }
            }
            if let Some(i) = hovered {
                let f = &t.folders[i];
                let (path, count, worst) = (f.path.clone(), f.count, f.worst);
                response.on_hover_ui_at_pointer(|ui| {
                    ui.label(theme::strong(path));
                    ui.label(fill(tr("Addresses: {n}"), &[("n", &number(count as u64))]));
                    ui.label(fill(
                        tr("Worst answer: {answer}"),
                        &[("answer", views::class_name(worst))],
                    ));
                });
            }
            None
        }
    }
}

/// A soft S-shaped line from a folder to one under it, across or down.
fn curve(painter: &egui::Painter, from: Pos2, to: Pos2, stroke: Stroke, vertical: bool) {
    let (b, c) = if vertical {
        let middle = (from.y + to.y) / 2.0;
        (pos2(from.x, middle), pos2(to.x, middle))
    } else {
        let middle = (from.x + to.x) / 2.0;
        (pos2(middle, from.y), pos2(middle, to.y))
    };
    let (a, d) = (from, to);
    let points: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            pos2(
                w[0] * a.x + w[1] * b.x + w[2] * c.x + w[3] * d.x,
                w[0] * a.y + w[1] * b.y + w[2] * c.y + w[3] * d.y,
            )
        })
        .collect();
    painter.add(egui::Shape::line(points, stroke));
}

/// The colours of the answers that occur, with their names.
fn legend(ui: &mut Ui, map: &SiteMap) {
    let p = theme::palette(ui);
    let mut seen: Vec<Class> = map.nodes.iter().map(|n| n.class).collect();
    seen.sort_by_key(|c| severity(*c));
    seen.dedup();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let font = egui::TextStyle::Small.resolve(ui.style());
        for c in seen {
            // One piece each, so that a whole piece moves to the next row when there is no room.
            let mut job = egui::text::LayoutJob::default();
            let format = |color| egui::TextFormat::simple(font.clone(), color);
            job.append("● ", 0.0, format(theme::class_color(&p, c)));
            job.append(views::class_name(c), 0.0, format(p.muted));
            ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
        }
    });
}

/// A large button for a picture, with a small drawing of it. It opens the window.
fn card(ui: &mut Ui, picture: Picture) -> egui::Response {
    let p = theme::palette(ui);
    let (pad, art) = (14.0, 72.0);
    let width = ui.available_width();
    let text_width = (width - art - 3.0 * pad).max(60.0);
    let wrap = Some(egui::TextWrapMode::Wrap);
    let name = egui::WidgetText::from(theme::strong(picture.name()).size(16.5)).into_galley(
        ui,
        wrap,
        text_width,
        egui::TextStyle::Body,
    );
    let help = egui::WidgetText::from(egui::RichText::new(picture.help()).small()).into_galley(
        ui,
        wrap,
        text_width,
        egui::TextStyle::Small,
    );
    let words = name.size().y + 4.0 + help.size().y;
    let height = words.max(art) + 2.0 * pad;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, picture.name()));
    let hover = response.hovered() || response.has_focus();
    let (fill, edge) = if hover {
        (
            p.sheet.lerp_to_gamma(p.tint, 0.55),
            Stroke::new(1.5, p.accent),
        )
    } else {
        (p.sheet, Stroke::new(1.0, p.line))
    };
    let painter = ui.painter();
    painter.rect(rect, 10, fill, edge, egui::StrokeKind::Inside);
    let art_rect = Rect::from_min_size(
        pos2(rect.left() + pad, rect.center().y - art / 2.0),
        Vec2::splat(art),
    );
    painter.rect_filled(art_rect, 8, p.tint);
    drawing(painter, art_rect.shrink(8.0), picture, &p);
    let x = art_rect.right() + pad;
    let top = rect.center().y - words / 2.0;
    let name_height = name.size().y;
    painter.galley(pos2(x, top), name, p.title);
    painter.galley(pos2(x, top + name_height + 4.0), help, p.muted);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(tr("Opens in a window of its own"))
}

/// A small drawing of a picture, for its button.
fn drawing(painter: &egui::Painter, r: Rect, picture: Picture, p: &theme::Palette) {
    let at = |x: f32, y: f32| r.min + vec2(x * r.width(), y * r.height());
    let thread = Stroke::new(1.4, p.muted.gamma_multiply(0.7));
    let ok = theme::class_color(p, Class::Ok);
    match picture {
        Picture::Folders => {
            let root = at(0.5, 0.08);
            let middle = [at(0.12, 0.5), at(0.5, 0.5), at(0.88, 0.5)];
            let leaves = [
                (0, at(0.0, 0.92)),
                (0, at(0.26, 0.92)),
                (2, at(0.74, 0.92)),
                (2, at(1.0, 0.92)),
            ];
            for m in middle {
                painter.line_segment([root, m], thread);
            }
            for (parent, leaf) in leaves {
                painter.line_segment([middle[parent], leaf], thread);
            }
            painter.circle_filled(root, 6.5, ok);
            let colours = [ok, theme::class_color(p, Class::Redirect), ok];
            for (m, c) in middle.into_iter().zip(colours) {
                painter.circle_filled(m, 5.0, c);
            }
            for (i, (_, leaf)) in leaves.into_iter().enumerate() {
                let c = if i == 2 {
                    theme::class_color(p, Class::ClientError)
                } else {
                    ok
                };
                painter.circle_filled(leaf, 3.5, c);
            }
        }
        Picture::Links => {
            let centre = at(0.5, 0.5);
            let around: Vec<Pos2> = (0..7)
                .map(|i| {
                    let a = i as f32 / 7.0 * std::f32::consts::TAU - 0.4;
                    let reach = if i % 2 == 0 { 0.46 } else { 0.34 };
                    at(0.5 + reach * a.cos(), 0.5 + reach * a.sin())
                })
                .collect();
            for (i, q) in around.iter().enumerate() {
                painter.line_segment([centre, *q], thread);
                if i % 3 == 0 {
                    painter.line_segment([*q, around[(i + 1) % around.len()]], thread);
                }
            }
            for (i, q) in around.iter().enumerate() {
                let c = match i {
                    2 => theme::class_color(p, Class::Redirect),
                    5 => theme::class_color(p, Class::ClientError),
                    _ => ok,
                };
                painter.circle_filled(*q, if i % 2 == 0 { 3.5 } else { 4.5 }, c);
            }
            painter.circle_filled(centre, 6.5, ok);
            painter.circle_stroke(centre, 9.5, Stroke::new(1.4, p.text));
        }
    }
}

/// The tab in the panel on the right: a large button for each picture, which opens the window.
pub fn tab(app: &mut App, ui: &mut Ui) {
    app.want_site_map();
    let empty = app
        .open
        .as_ref()
        .and_then(|o| o.site_map.as_ref())
        .is_some_and(|m| m.nodes.is_empty());
    ui.add_space(4.0);
    let intro = theme::muted(
        ui,
        tr("Pictures of the whole website. Each opens in a window of its own."),
    );
    ui.label(intro.small());
    ui.add_space(6.0);
    if empty {
        theme::empty(ui, tr("Nothing to draw yet."), "");
        return;
    }
    let mut s = app.visual.lock();
    for picture in Picture::ALL {
        if card(ui, picture).clicked() {
            s.picture = Some(picture);
            s.window = true;
        }
        ui.add_space(8.0);
    }
}

/// The window of its own, while it is open. It draws by itself, so the main window doesn't
/// have to repaint with it.
pub fn window(app: &mut App) {
    let shown: Vec<String> = std::mem::take(&mut app.visual.lock().show);
    for url in shown {
        app.actions.push(Action::GoTo(url));
    }
    if !app.visual.window() {
        return;
    }
    let Some(map) = app.open.as_ref().and_then(|o| o.site_map.clone()) else {
        app.want_site_map();
        return;
    };
    let shared = app.visual.shared.clone();
    {
        let mut s = app.visual.lock();
        s.keep(&map);
        if s.picture.is_none() {
            s.picture = Some(Picture::Links);
        }
    }
    let builder = egui::ViewportBuilder::default()
        .with_title(tr("SpiderCraft – pictures of the website"))
        .with_inner_size([1200.0, 820.0])
        .with_min_inner_size([560.0, 400.0]);
    let id = egui::ViewportId::from_hash_of("spidercraft-pictures");
    app.ctx
        .show_viewport_deferred(id, builder, move |ui, _class| {
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            if ui.input(|i| i.viewport().close_requested()) {
                s.window = false;
                return;
            }
            let Some(map) = s.map.clone() else { return };
            let p = theme::palette(ui);
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    window_body(ui, &mut s, &map);
                    // Links left out or taken back: the map is built again at once.
                    if s.leave != s.built_with {
                        s.keep(&map);
                    }
                });
        });
}

/// What the window holds: its own tools, the picture and the page chosen.
fn window_body(ui: &mut Ui, s: &mut Pictures, map: &SiteMap) {
    let p = theme::palette(ui);
    let picture = s.picture.unwrap_or(Picture::Links);
    ui.horizontal_wrapped(|ui| {
        for choice in Picture::ALL {
            if ui
                .add(egui::Button::selectable(picture == choice, choice.name()))
                .on_hover_text(choice.help())
                .clicked()
            {
                s.picture = Some(choice);
            }
        }
        ui.separator();
        if picture == Picture::Links {
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut s.find)
                        .id_salt("find-page")
                        .hint_text(tr("Find a page"))
                        .prefix(theme::search_sign())
                        .desired_width(220.0),
                )
                .accessible_name(tr("Find a page"));
            let go = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if go {
                centre_on_match(s);
            }
            if let Some(g) = &s.graph
                && !s.find.trim().is_empty()
            {
                let n = g.matches(&s.find).len();
                let text = fill(tr("{n} found"), &[("n", &number(n as u64))]);
                ui.label(theme::muted(ui, text));
            }
            ui.separator();
            crate::detail::leave_menu(ui, "map-leave", &mut s.leave);
            ui.separator();
        }
        if picture == Picture::Folders {
            for (down, name, help) in [
                (false, tr("Across"), tr("The tree grows to the right")),
                (true, tr("Down"), tr("The tree grows downwards")),
            ] {
                if ui
                    .add(egui::Button::selectable(s.vertical == down, name))
                    .on_hover_text(help)
                    .clicked()
                    && s.vertical != down
                {
                    s.vertical = down;
                    s.cameras[1] = Camera::default();
                }
            }
            ui.separator();
        }
        let camera = &mut s.cameras[1];
        if ui
            .button("−")
            .on_hover_text(tr("Zoom out"))
            .accessible_name(tr("Zoom out"))
            .clicked()
        {
            camera.zoom_by(1.0 / 1.6, Vec2::ZERO);
        }
        if ui
            .button("+")
            .on_hover_text(tr("Zoom in"))
            .accessible_name(tr("Zoom in"))
            .clicked()
        {
            camera.zoom_by(1.6, Vec2::ZERO);
        }
        if ui
            .button(tr("Fit"))
            .on_hover_text(tr("Show the whole picture"))
            .clicked()
        {
            *camera = Camera::default();
            if let Some(g) = s.graph.as_mut() {
                g.refit();
            }
        }
        ui.checkbox(&mut s.names, tr("Names"))
            .on_hover_text(tr("Write the names of the pages beside the dots"));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::muted(ui, picture.help()).small());
    });
    legend(ui, map);
    let hint = match picture {
        Picture::Links => tr(
            "Scroll to zoom and drag to move. Drag a dot to move it; it stays where you put it. Click a page to see its links, double-click to see it all.",
        ),
        Picture::Folders => tr("Scroll to zoom, drag to move, double-click to see it all."),
    };
    let hint = theme::muted(ui, hint);
    ui.label(hint.small());
    ui.add_space(6.0);
    // The page chosen, with its details, below the picture.
    let details = 64.0;
    let room = ui.available_size() - vec2(0.0, if s.chosen.is_some() { details } else { 0.0 });
    let size = room.max(vec2(200.0, 200.0));
    if let Some(i) = draw(ui, s, picture, 1, size) {
        s.chosen = (s.chosen != Some(i)).then_some(i);
    }
    let Some(i) = s.chosen else { return };
    let Some(g) = &s.graph else { return };
    let (url, name) = (g.urls[i].clone(), g.names[i].clone());
    let (class, links_in, links_out) = (g.classes[i], g.links_in[i], g.links_out[i]);
    egui::Frame::new()
        .fill(p.sheet)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(theme::strong(&name).color(p.accent));
                    let line = format!(
                        "{} · {} · {}",
                        views::shorten(&url),
                        views::class_name(class),
                        fill(
                            tr("Links in: {n} · out: {out}"),
                            &[
                                ("n", &number(links_in as u64)),
                                ("out", &number(links_out as u64))
                            ],
                        )
                    );
                    ui.label(theme::muted(ui, line));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Close")).clicked() {
                        s.chosen = None;
                    }
                    if ui
                        .button(tr("Show in the list"))
                        .on_hover_text(tr("Choose this address in the main window"))
                        .clicked()
                    {
                        s.show.push(url.clone());
                    }
                });
            });
        });
}

/// Move the window's picture to the first page found, zoomed in, and choose it.
fn centre_on_match(s: &mut Pictures) {
    let Some(g) = &s.graph else { return };
    let Some(&i) = g.matches(&s.find).first() else {
        return;
    };
    let point = g.pos[i].to_pos2() - g.view.center();
    s.chosen = Some(i);
    let base = s.bases[1];
    let camera = &mut s.cameras[1];
    camera.zoom = camera.zoom.max(3.0);
    camera.pan = -point * base * camera.zoom;
}

#[cfg(test)]
mod tests {
    use super::*;
    use spidercraft_store::{MapEdge, MapNode};

    fn link(source: i64, target: i64, kind: &str, position: &str) -> MapEdge {
        MapEdge {
            source,
            target,
            kind: kind.into(),
            position: Some(position.into()),
        }
    }

    fn links(pairs: impl IntoIterator<Item = (i64, i64)>) -> Vec<MapEdge> {
        pairs
            .into_iter()
            .map(|(a, b)| link(a, b, "hyperlink", "content"))
            .collect()
    }

    fn node(id: i64, url: &str, depth: u32, class: Class) -> MapNode {
        MapNode {
            id,
            url: url.into(),
            title: None,
            depth: Some(depth),
            class,
            content: Content::Page,
            indexable: Some(true),
            canonical: None,
            last_modified: None,
        }
    }

    #[test]
    fn folders_count_their_addresses_and_their_worst_answer() {
        let map = SiteMap {
            nodes: vec![
                node(1, "http://e.com/", 0, Class::Ok),
                node(2, "http://e.com/blog/", 1, Class::Ok),
                node(3, "http://e.com/blog/a.html", 2, Class::ClientError),
                node(4, "http://e.com/blog/2024/b.html", 2, Class::Ok),
                node(5, "http://e.com/about", 1, Class::Redirect),
            ],
            edges: [
                links([(1, 2), (2, 3), (2, 4), (1, 5)]),
                // The same pair again from the menu, and a canonical: one line, and none.
                vec![
                    link(1, 2, "hyperlink", "nav"),
                    link(3, 4, "canonical", "head"),
                ],
            ]
            .concat(),
        };
        let t = Tree::new(&map);
        assert_eq!(t.folders[0].name, "e.com");
        assert_eq!(t.folders[0].count, 5);
        assert_eq!(t.folders[0].worst, Class::ClientError);
        let blog = t.folders.iter().find(|f| f.path == "/blog/").unwrap();
        assert_eq!((blog.count, blog.worst), (3, Class::ClientError));
        let year = t.folders.iter().find(|f| f.path == "/blog/2024/").unwrap();
        assert_eq!(year.count, 1);
        let g = Graph::new(&map, None, &only_links());
        assert_eq!(g.edges.len(), 4);
        // Leaving out the content leaves the menu's link; taking back canonicals adds one.
        let menu_only = only_links().without_place("content");
        assert_eq!(Graph::new(&map, None, &menu_only).edges.len(), 1);
        assert_eq!(Graph::new(&map, None, &Leave::default()).edges.len(), 5);
        let at = |url: &str| g.urls.iter().position(|u| u == url).unwrap();
        let blog = at("http://e.com/blog/");
        assert_eq!((g.links_in[blog], g.links_out[blog]), (1, 2));
        assert_eq!(g.names[at("http://e.com/blog/a.html")], "a.html");
        assert_eq!(g.names[at("http://e.com/")], "/");
    }

    #[test]
    fn names_are_titles_cut_short() {
        assert_eq!(page_name("http://e.com/x/", Some("  Home  ")), "Home");
        assert_eq!(page_name("http://e.com/x/", None), "x");
        let long = "A title that goes on for much longer than anyone would like to read";
        let short = page_name("http://e.com/", Some(long));
        assert!(
            short.ends_with('…') && short.chars().count() <= NAME_CHARS + 1,
            "{short}"
        );
    }

    #[test]
    fn the_link_map_comes_to_rest() {
        let nodes: Vec<MapNode> = (0..60)
            .map(|i| node(i, &format!("http://e.com/{i}"), (i % 4) as u32, Class::Ok))
            .collect();
        let edges = links((1..60).map(|i| (i / 2, i)));
        let mut g = Graph::new(&SiteMap { nodes, edges }, None, &only_links());
        while g.settle(Duration::from_millis(50)) {}
        assert_eq!(g.steps, STEPS);
        assert!(g.pos.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        assert_eq!(g.matches("http://e.com/5").len(), 11);
    }

    #[test]
    fn a_dot_moved_by_hand_stays_where_it_is_put() {
        let nodes: Vec<MapNode> = (0..30)
            .map(|i| node(i, &format!("http://e.com/{i}"), (i % 3) as u32, Class::Ok))
            .collect();
        let edges = links((1..30).map(|i| (i / 3, i)));
        let mut g = Graph::new(&SiteMap { nodes, edges }, None, &only_links());
        while g.settle(Duration::from_millis(50)) {}
        let view = g.view;
        let fit = Fit::new(
            Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)),
            view,
            Camera::default(),
        );
        let i = 7;
        let at = fit.on_screen(g.pos[i]);
        assert_eq!(
            g.hit(&fit, 1.0, at + vec2(2.0, 1.0)),
            Some(i),
            "the dot under the pointer"
        );
        assert_eq!(g.hit(&fit, 1.0, pos2(-500.0, -500.0)), None);
        let target = g.pos[i] + vec2(300.0, -200.0);
        let others: Vec<Vec2> = g.pos.clone();
        g.drag(i, vec2(300.0, -200.0));
        while g.settle(Duration::from_millis(50)) {}
        assert_eq!(g.pos[i], target, "it stays");
        assert!(g.pinned[i]);
        let mut still = g.pos.iter().zip(&others).enumerate();
        assert!(still.all(|(j, (a, b))| j == i || a == b), "the others stay");
        assert_eq!(g.view, view, "the picture doesn't jump");
        // Laid out again, as when the crawl goes on, the moved dot still stays.
        g.steps = 0;
        while g.settle(Duration::from_millis(50)) {}
        assert_eq!(g.pos[i], target);
        g.refit();
        assert!(g.view.contains(target.to_pos2()));
    }

    #[test]
    fn pages_are_spread_out() {
        // A site where every page links to the same few pages, as menus do.
        let n = 200;
        let nodes: Vec<MapNode> = (0..n)
            .map(|i| {
                node(
                    i,
                    &format!("http://e.com/{i}"),
                    u32::from(i >= 6),
                    Class::Ok,
                )
            })
            .collect();
        let edges = links((6..n).flat_map(|i| (0..6).map(move |m| (i, m))));
        let mut g = Graph::new(&SiteMap { nodes, edges }, None, &only_links());
        while g.settle(Duration::from_millis(50)) {}
        let mut closest = f32::MAX;
        for a in 0..g.pos.len() {
            for b in a + 1..g.pos.len() {
                closest = closest.min((g.pos[a] - g.pos[b]).length());
            }
        }
        // Fitted to a window, the closest two are still apart.
        let size = g.view.size().max_elem();
        assert!(closest / size * 1100.0 > 6.0, "closest {closest} in {size}");
    }

    #[test]
    fn the_tree_grows_across_or_down() {
        let a = vec2(2.0, 5.0);
        let (across, down) = (Tree::point(a, false), Tree::point(a, true));
        assert!(across.x > across.y && down.y < down.x);
        assert_eq!(down, vec2(5.0 * TREE_SIDEWAYS, 2.0 * TREE_DOWN));
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let mut c = Camera::default();
        let at = vec2(100.0, 50.0);
        c.zoom_by(2.0, at);
        // The point at \`at\` before is still at \`at\`: pan + (at - pan_before) * 2 == at.
        assert!((c.pan + (at - Vec2::ZERO) * 2.0 - at).length() < 1e-3);
        c.zoom_by(1000.0, Vec2::ZERO);
        assert_eq!(c.zoom, *ZOOM.end());
    }
}
