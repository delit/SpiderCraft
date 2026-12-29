//! Drives the real window, without a screen, against the local test site.
//!
//! With `SPIDERCRAFT_PICTURES=<folder>` set, pictures of the window are saved there. With
//! `SPIDERCRAFT_PICTURES_DARK` set too, they are all in the dark look, as in the README.

use calamine::{Data, Reader, Xlsx, open_workbook};
use eframe::egui::{Key, Modifiers, Ui, accesskit::Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use spidercraft_core::RunState;
use spidercraft_core::config::{RobotsMode, ScopeMode};
use spidercraft_core::rules::{Lang, together};
use spidercraft_desktop::export::{Part, Report, Whose};
use spidercraft_desktop::i18n::Language;
use spidercraft_desktop::prefs::{Prefs, Theme};
use spidercraft_desktop::views::View;
use spidercraft_desktop::{App, Paths, export};
use spidercraft_store::{Class, Content, CrawlState, Filter, Side, Store};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A test site on a thread of its own; returns its port.
fn site(pages: u64) -> u16 {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(l.local_addr().unwrap().port()).unwrap();
            spidercraft_testsite::serve(l, pages).await.unwrap();
        });
    });
    rx.recv().unwrap()
}

/// The app is made in the first frame, as it needs the window.
struct Shell {
    folder: PathBuf,
    app: Option<App>,
}

impl Shell {
    fn show(ui: &mut Ui, shell: &mut Shell) {
        if let Some(app) = &mut shell.app {
            return app.show(ui);
        }
        // Fonts and styles count from the next frame.
        let paths = Paths {
            crawls: shell.folder.join("crawls"),
            prefs: shell.folder.join("desktop.json"),
        };
        shell.app = Some(App::new(ui.ctx(), paths).unwrap());
    }
}

/// Number of stored crawls, once they have been listed.
fn stored(a: &App) -> Option<usize> {
    a.crawls.list.as_ref().map(Vec::len)
}

struct Window {
    h: Harness<'static, Shell>,
    folder: PathBuf,
    name: &'static str,
}

impl Window {
    /// A window with its own empty folder for crawls and settings.
    fn new(name: &'static str, change: impl FnOnce(&mut Prefs)) -> Window {
        let folder =
            std::env::temp_dir().join(format!("spidercraft-window-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut prefs = Prefs {
            language: Language::English,
            theme: Theme::Light,
            ..Default::default()
        };
        // As when the language is chosen, whatever the computer's own language is.
        prefs.crawl.checks.non_descriptive_anchors = together(&[Lang::En], |p| p.links);
        prefs.crawl.checks.soft_404_phrases = together(&[Lang::En], |p| p.not_found);
        prefs.crawl.content.placeholder_phrases = together(&[Lang::En], |p| p.filler);
        change(&mut prefs);
        if std::env::var_os("SPIDERCRAFT_PICTURES_DARK").is_some() {
            prefs.theme = Theme::Dark;
        }
        prefs.save(&folder.join("desktop.json")).unwrap();
        Window::reopen(name, folder)
    }

    fn reopen(name: &'static str, folder: PathBuf) -> Window {
        let shell = Shell {
            folder: folder.clone(),
            app: None,
        };
        let h = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .build_ui_state(Shell::show, shell);
        let mut w = Window { h, folder, name };
        w.steps(4);
        w
    }

    fn app(&self) -> &App {
        self.h.state().app.as_ref().unwrap()
    }

    fn app_mut(&mut self) -> &mut App {
        self.h.state_mut().app.as_mut().unwrap()
    }

    fn steps(&mut self, n: usize) {
        for _ in 0..n {
            self.h.step();
        }
    }

    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let started = Instant::now();
        while !done(self.app()) {
            let told: Vec<_> = self.app().notices.iter().map(|n| n.text.clone()).collect();
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "waited too long for: {what}; messages: {told:?}"
            );
            self.h.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        self.steps(3);
    }

    /// Nothing is being read any more.
    #[track_caller]
    fn settle(&mut self) {
        self.steps(2);
        self.wait("the list", |a| !a.table.waiting);
        for _ in 0..12 {
            self.h.step();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Whether a text shows within a few seconds, which it may take on a busy computer.
    fn appears(&mut self, label: &str) -> bool {
        for _ in 0..300 {
            if self.h.query_by_label(label).is_some() {
                return true;
            }
            self.h.step();
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[track_caller]
    fn press(&mut self, label: &str) {
        self.h.get_by_role_and_label(Role::Button, label).click();
        self.steps(3);
    }

    /// Click a switch at the foot of the views; a view can have the same name.
    fn switch(&mut self, label: &str) {
        self.h
            .get_all_by_role(Role::Button)
            .filter(|n| n.accesskit_node().label().is_some_and(|l| l == label))
            .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .expect("the switch")
            .click();
        self.steps(3);
    }

    /// Turn the wheel down over a point, as far as it goes.
    fn scroll_down(&mut self, at: eframe::egui::Pos2) {
        use eframe::egui::{Event, MouseWheelUnit, TouchPhase};
        self.h.event(Event::PointerMoved(at));
        self.steps(1);
        for _ in 0..10 {
            self.h.event(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, -400.0),
                modifiers: Modifiers::NONE,
                phase: TouchPhase::Move,
                source: eframe::egui::MouseWheelSource::Unknown,
            });
            self.steps(1);
        }
        self.steps(10);
    }

    /// Press the pointer at a point, move it in a few steps, and let go.
    fn drag(&mut self, from: eframe::egui::Pos2, by: eframe::egui::Vec2) {
        use eframe::egui::{Event, PointerButton};
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.h.event(Event::PointerMoved(from));
        self.steps(1);
        self.h.event(button(from, true));
        self.steps(1);
        for k in 1..=6 {
            self.h
                .event(Event::PointerMoved(from + by * (k as f32 / 6.0)));
            self.steps(1);
        }
        self.h.event(button(from + by, false));
        self.steps(2);
    }

    /// Type into the field that has the focus.
    fn type_text(&mut self, text: &str) {
        self.h.event(eframe::egui::Event::Text(text.to_string()));
        self.steps(2);
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        self.h.key_press_modifiers(modifiers, key);
        self.steps(2);
    }

    #[track_caller]
    fn crawl(&mut self, address: &str) {
        self.app_mut().address = address.into();
        self.press("Start");
        self.wait("the crawl to end", |a| {
            a.running.is_none()
                && !a.starting
                && a.open
                    .as_ref()
                    .is_some_and(|o| o.snapshot.info.state == CrawlState::Finished)
                && a.open.as_ref().unwrap().snapshot.audit.is_some()
        });
        self.settle();
    }

    fn picture(&mut self, name: &str) {
        let Some(folder) = std::env::var_os("SPIDERCRAFT_PICTURES") else {
            return;
        };
        let folder = PathBuf::from(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let image = self.h.render().expect("draw the window");
        image
            .save(folder.join(format!("{}-{name}.png", self.name)))
            .unwrap();
    }

    /// Address, code and title of every row of the list.
    fn listed(&self) -> Vec<(String, Option<u16>)> {
        let a = self.app();
        let store = Store::open(&a.open.as_ref().unwrap().path).unwrap();
        store
            .url_rows(&a.table.ids, &Filter::None)
            .unwrap()
            .into_iter()
            .map(|r| (r.row.url, r.row.status))
            .collect()
    }
}

/// The address field: the text field at the top of the window.
fn address_field(w: &Window) -> eframe::egui::Rect {
    w.h.get_all_by_role(Role::TextInput)
        .map(|n| n.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap()
}

impl Drop for Window {
    fn drop(&mut self) {
        // The crawls are still open here; the folder is in the computer's temp folder.
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn crawl_look_filter_search_and_export() {
    let port = site(50);
    let mut w = Window::new("results", |_| {});
    w.picture("1-welcome");

    // The address field has the focus from the start, and Enter starts the crawl.
    w.type_text(&format!("127.0.0.1:{port}"));
    assert_eq!(w.app().address, format!("127.0.0.1:{port}"));
    w.key(Modifiers::NONE, Key::Enter);
    w.wait("numbers during the crawl", |a| {
        a.is_live() && a.open.as_ref().unwrap().snapshot.overview.count(|_| true) > 0
    });
    assert_eq!(w.app().table.view, View::Summary, "the first page");
    w.picture("2-crawling");
    w.app_mut().table.show(View::All, Filter::None);
    w.wait("rows during the crawl", |a| !a.table.ids.is_empty());
    w.wait("the crawl to end", |a| {
        a.running.is_none()
            && a.open.as_ref().unwrap().snapshot.info.state == CrawlState::Finished
            && a.open.as_ref().unwrap().snapshot.audit.is_some()
    });
    w.settle();
    assert_eq!(w.app().table.ids.len(), 47, "the same as the command line");
    assert_eq!(w.app().prefs.recent, [format!("http://127.0.0.1:{port}/")]);
    w.picture("3-all");

    // Click a finding: its addresses and its explanation are shown.
    let check = spidercraft_core::rules::CHECKS
        .iter()
        .find(|c| c.id == "response.client_error")
        .unwrap();
    let text = spidercraft_core::rules::text(check.id, spidercraft_core::rules::Lang::En).unwrap();

    let found = w.app().open.as_ref().unwrap().counts[0][check.id];
    let label = text.name.clone();
    w.h.get_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with(&label))
        })
        .expect("the finding is listed")
        .click();
    w.settle();
    assert_eq!(w.app().table.filter, Filter::Check(check.id.into()));
    assert_eq!(w.app().table.ids.len() as u64, found);
    assert!(w.h.query_by_label(&text.fix).is_some(), "how to fix it");
    w.picture("4-finding");

    // Search within all addresses, with and without a regular expression.
    w.key(Modifiers::NONE, Key::Escape);
    w.app_mut().table.show(View::All, Filter::None);
    w.key(Modifiers::COMMAND, Key::F);
    w.type_text("chain-");
    w.settle();
    let chain = w.listed();
    assert!(!chain.is_empty() && chain.iter().all(|(u, _)| u.contains("chain-")));
    w.app_mut().table.search.clear();
    w.settle();
    w.h.get_by_label(".*").click();
    w.app_mut().table.search = "[".into();
    w.settle();
    assert!(w.appears("The search can't be read"));
    w.h.get_by_label("Address only").click();
    w.app_mut().table.search = "\\.html$".into();
    w.settle();
    let html = w.listed();
    assert!(!html.is_empty() && html.iter().all(|(u, _)| u.ends_with(".html")));
    w.app_mut().table.search.clear();

    // Filter on a class of answers, sort by clicking a header, and pick a row with the keys.
    w.app_mut()
        .table
        .show(View::Responses, Filter::Class(Class::ClientError));
    w.settle();
    let refused = w.listed();
    assert!(
        !refused.is_empty()
            && refused
                .iter()
                .all(|(_, s)| s.is_some_and(|s| (400..500).contains(&s)))
    );
    // The kind of answer opens into its codes, and one code shows only its addresses.
    let code_404 =
        w.h.get_all_by_role(Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with("404"))
            })
            .expect("a filter for 404");
    code_404.click();
    w.settle();
    assert_eq!(w.app().table.filter, Filter::Code(404));
    w.picture("4-code");
    let missing = w.listed();
    assert!(!missing.is_empty() && missing.len() < refused.len());
    assert!(missing.iter().all(|(_, s)| *s == Some(404)), "{missing:?}");
    // A name that is cut short shows in full on hover.
    w.app_mut().table.show(View::H1, Filter::None);
    w.settle();
    let long = "Same main heading on several pages";
    let named = |w: &Window| w.h.get_all_by_label_contains(long).count();
    let before = named(&w);
    w.h.get_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().is_some_and(|l| l.contains(long)))
        .expect("the filter")
        .hover();
    std::thread::sleep(Duration::from_millis(600));
    w.steps(8);
    w.picture("4-whole-name");
    assert!(named(&w) > before, "the whole name on hover");
    // One switch keeps every view to the website's own addresses.
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    assert_eq!(w.app().table.ids.len(), 47);
    w.switch("Internal");
    w.steps(3);
    w.settle();
    assert!(w.app().prefs.only_internal);
    let own = w.listed();
    assert_eq!(own.len(), 44);
    assert!(own.iter().all(|(u, _)| u.starts_with("http://127.0.0.1:")));
    w.picture("4-only-internal");
    // The other switch takes over: only other websites, and only what is wrong with them.
    w.switch("External");
    w.steps(3);
    w.settle();
    assert_eq!(w.app().prefs.side(), Side::External);
    let other = w.listed();
    assert_eq!(other.len(), 3);
    assert!(!other.iter().any(|(u, _)| own.iter().any(|(o, _)| o == u)));
    w.picture("4-only-external");
    // A view of pages can't be shown for them, and is not offered.
    assert!(!View::Titles.fits(Side::External) && View::Images.fits(Side::External));
    w.switch("External");
    w.steps(3);
    w.settle();
    assert_eq!(w.app().table.ids.len(), 47);
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    w.press("Address");
    w.settle();
    let urls: Vec<_> = w.listed().into_iter().map(|(u, _)| u).collect();
    let mut sorted = urls.clone();
    sorted.sort();
    assert_eq!(urls, sorted);
    // The whole header cell can be clicked, and it says which way it is sorted.
    let head =
        w.h.get_all_by_role(Role::Button)
            .find(|n| {
                n.accesskit_node().label().is_some_and(|l| {
                    l.starts_with("Address ") && (l.ends_with('▲') || l.ends_with('▼'))
                })
            })
            .expect("the sorted header with its arrow");
    assert!(head.rect().width() > 300.0, "{:?}", head.rect());
    w.app_mut().focus_address = false;
    w.h.get_all_by_label(&format!("http://127.0.0.1:{port}/"))
        .next()
        .expect("the start address is on screen")
        .click();
    w.wait("details", |a| a.open.as_ref().unwrap().detail.is_some());
    let detail = w.app().open.as_ref().unwrap().detail.as_ref().unwrap();
    let home = detail.row.id;
    assert!(detail.links_out.1 > 5 && !detail.headers.is_empty());
    w.key(Modifiers::NONE, Key::ArrowDown);
    w.wait("the next row", |a| {
        a.open
            .as_ref()
            .unwrap()
            .detail
            .as_ref()
            .is_some_and(|d| d.row.id != home)
    });
    w.key(Modifiers::NONE, Key::ArrowUp);
    w.settle();
    for tab in ["Outlinks", "Images", "Findings", "Inlinks"] {
        // Every one of them can be exported where it is shown.
        let node =
            w.h.get_all_by_role(Role::Button)
                .rfind(|n| {
                    n.accesskit_node()
                        .label()
                        .is_some_and(|l| l.starts_with(&format!("{tab} (")))
                })
                .unwrap_or_else(|| panic!("{tab}"));
        node.click();
        w.steps(3);
        if tab == "Outlinks" {
            w.picture("5-links-out");
        }
        let button = w.h.get_by_role_and_label(Role::Button, "Export…");
        assert!(!button.accesskit_node().is_disabled(), "{tab}");
    }
    for tab in ["Search preview", "Response headers", "Source"] {
        w.press(tab);
        w.picture(&format!("6-{tab}"));
    }
    assert!(w.h.query_by_label("The source was not saved").is_some());

    // Select everything and export it, with the chosen columns.
    w.key(Modifiers::COMMAND, Key::A);
    assert_eq!(w.app().table.selected.len(), 47);
    let file = w.folder.join("view.csv");
    let job = export::job(w.app(), export::Report::Selection).unwrap();
    assert_eq!(export::write(&job, &file).unwrap(), 47);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("\u{feff}Address,Code,Type,"), "{text}");
    let has = export::Has::of(w.app());
    for report in export::Report::WHOLE.into_iter().filter(|r| has.can(*r)) {
        let job = export::job(w.app(), report).unwrap();
        assert!(export::write(&job, &file).unwrap() > 0, "{report:?}");
    }

    w.app_mut().table.show(View::Summary, Filter::None);
    w.steps(4);
    w.picture("7-summary");
}

#[test]
fn robots_can_be_turned_off_and_settings_are_kept() {
    let port = site(50);
    let mut w = Window::new("settings", |p| p.crawl.scope = ScopeMode::Host);
    w.crawl(&format!("http://127.0.0.1:{port}/"));
    let blocked = |w: &Window| {
        w.app()
            .open
            .as_ref()
            .unwrap()
            .snapshot
            .overview
            .count(|t| t.class == Class::Blocked)
    };
    assert!(blocked(&w) > 0, "robots.txt is followed from the start");

    w.press("Settings");
    w.picture("1-scope");
    // One choice for all files, or one for each kind, and the rare kinds folded away.
    assert!(w.h.query_by_label("Scripts: Only list").is_none());
    w.h.get_by_role_and_label(Role::RadioButton, "Links and images")
        .scroll_to_me();
    w.steps(12);
    w.picture("1e-scope-files");
    w.h.get_by_role_and_label(Role::RadioButton, "My own")
        .click();
    w.steps(4);
    w.h.get_by_role_and_label(Role::RadioButton, "Scripts: Only list")
        .scroll_to_me();
    w.steps(12);
    w.h.get_by_role_and_label(Role::RadioButton, "Scripts: Only list")
        .click();
    w.steps(3);
    assert!(w.h.query_by_label("Canonicals: Crawl").is_none());
    // A list is crawled as it is, so how much of the website isn't asked.
    assert!(w.h.query_by_label("How much of the website?").is_some());
    w.h.get_by_role_and_label(Role::RadioButton, "List of addresses")
        .scroll_to_me();
    w.steps(12);
    w.h.get_by_role_and_label(Role::RadioButton, "List of addresses")
        .click();
    w.steps(3);
    w.picture("1b-scope-list");
    assert!(w.h.query_by_label("How much of the website?").is_none());
    w.h.get_by_role_and_label(Role::RadioButton, "Whole website")
        .click();
    w.steps(3);
    w.h.get_by_label("Special links between pages")
        .scroll_to_me();
    w.steps(12);
    w.h.get_by_label("Special links between pages").click();
    w.steps(12);
    w.picture("1c-scope-links");
    w.h.get_by_role_and_label(Role::RadioButton, "Canonicals: Skip")
        .scroll_to_me();
    w.steps(12);
    w.h.get_by_role_and_label(Role::RadioButton, "Canonicals: Skip")
        .click();
    w.steps(3);
    w.picture("1d-scope-special");
    w.press("robots.txt and nofollow");
    w.picture("2-robots");
    w.h.get_by_label("Follow nofollow links within the website")
        .scroll_to_me();
    w.steps(12);
    w.h.get_by_label("Follow nofollow links within the website")
        .hover();
    w.steps(4);
    w.picture("2a-row-hover");
    w.h.get_by_label("Turn robots.txt off").scroll_to_me();
    w.steps(12);
    w.h.get_by_label("Turn robots.txt off").click();
    w.steps(2);
    // The other groups of sections are closed until their name is clicked.
    let page_content = |w: &Window| {
        w.h.query_by_role_and_label(Role::Button, "Save source code")
            .is_some()
    };
    assert!(!page_content(&w));
    w.press("Page content");
    assert!(page_content(&w));
    // Opening a group shows its first section at once.
    assert!(
        w.h.query_all_by_label("Which text on a page counts?")
            .count()
            > 0,
        "its first section is shown"
    );
    // One group at a time: the first one closed.
    assert!(
        w.h.query_by_role_and_label(Role::Button, "robots.txt and nofollow")
            .is_none()
    );
    w.press("Save source code");
    w.h.get_by_label("Save the source of pages").click();
    w.steps(2);
    w.picture("2b-content");
    for (n, section) in [
        "Include or skip addresses",
        "Crawl limits",
        "Clean up addresses",
        "Speed and retries",
        "Run JavaScript",
        "User agent, headers, cookies",
        "Password-protected sites",
        "What counts as content",
        "Find words and phrases",
        "Choose checks",
        "Thresholds",
        "Phrases and parameters",
        "Export",
        "Segments",
        "AI assistants (MCP)",
        "Language and appearance",
    ]
    .iter()
    .enumerate()
    {
        // One group of sections is open at a time.
        let group = match *section {
            "Include or skip addresses" => Some("Which pages"),
            "Speed and retries" => Some("Fetching pages"),
            "What counts as content" => Some("Page content"),
            "Choose checks" => Some("Checks"),
            "Export" => Some("Results"),
            "AI assistants (MCP)" => Some("App"),
            _ => None,
        };
        if let Some(group) = group {
            w.press(group);
        }
        // The lower pane behind the window has a tab with one of these names.
        w.h.get_all_by_role_and_label(Role::Button, section)
            .next_back()
            .unwrap()
            .click();
        w.steps(3);
        w.picture(&format!("3-{n}-{section}"));
        // The examples follow the rules at once.
        let choose = |w: &mut Window, name: &str| {
            w.h.get_by_role_and_label(Role::CheckBox, name).click();
            w.steps(3);
        };
        if *section == "Include or skip addresses" {
            let address = "https://example.com/products/shoes?sort=price";
            let is = |w: &Window, word: &str| {
                w.h.query_by_label(&format!("{address}: {word}")).is_some()
            };
            assert!(is(&w, "Crawled"));
            choose(&mut w, "Sorting and filters");
            assert!(is(&w, "Left out"));
            w.h.get_by_label("How to write").scroll_to_me();
            w.steps(12);
            w.picture("3e-filters-end");
            w.h.get_by_role_and_label(Role::CheckBox, "Sorting and filters")
                .scroll_to_me();
            w.steps(12);
            choose(&mut w, "Sorting and filters");
            assert!(is(&w, "Crawled"));
        }
        if *section == "Clean up addresses" {
            let sum = |w: &Window, n: usize| {
                let text = format!("Different addresses in the examples: 5 before, {n} after");
                w.h.query_by_label(&text).is_some()
            };
            assert!(sum(&w, 4), "# is removed from the start");
            for name in [
                "Visitor sessions",
                "Campaign codes (utm)",
                "http to https",
                "Without www",
            ] {
                w.h.get_by_role_and_label(Role::CheckBox, name)
                    .scroll_to_me();
                w.steps(12);
                choose(&mut w, name);
            }
            assert!(sum(&w, 1));
            w.picture("3f-clean-end");
            // The test's website has no https; what was added goes away with a click.
            choose(&mut w, "http to https");
            assert!(sum(&w, 2));
            w.h.get_by_label("One page, one address").scroll_to_me();
            w.steps(12);
            w.picture("3g-clean-start");
        }
        if *section == "What counts as content" || *section == "Crawl limits" {
            w.h.get_by_role_and_label(Role::RadioButton, "My own")
                .click();
            w.steps(4);
            w.picture(&format!("3j-own-{}", &section[..5]));
            let (first, shown) = if *section == "Crawl limits" {
                ("When everything is found", "Number of addresses")
            } else {
                ("All but menus and footers", "Parts to leave out")
            };
            assert!(w.h.query_all_by_label(shown).next().is_some());
            w.h.get_by_role_and_label(Role::RadioButton, first).click();
            w.steps(4);
            assert!(w.h.query_all_by_label(shown).next().is_none());
        }
        if *section == "Speed and retries" {
            w.h.get_by_role_and_label(Role::RadioButton, "My own")
                .click();
            w.steps(4);
            w.picture("3h-own-speed");
            w.h.get_by_label("New tries after “too many requests”")
                .scroll_to_me();
            w.steps(12);
            w.picture("3h-retries");
            w.h.get_by_role_and_label(Role::RadioButton, "Gentle")
                .scroll_to_me();
            w.steps(12);
            assert!(
                w.h.query_by_label("Requests at the same time").is_some(),
                "one's own numbers"
            );
            w.h.get_by_role_and_label(Role::RadioButton, "Gentle")
                .click();
            w.steps(4);
            assert!(w.h.query_by_label("Requests at the same time").is_none());
            // The crawl at the end shouldn't take long.
            w.h.get_by_role_and_label(Role::RadioButton, "Fast").click();
            w.steps(4);
        }
        if *section == "User agent, headers, cookies" {
            w.h.get_by_role_and_label(Role::RadioButton, "Googlebot")
                .click();
            w.steps(3);
            w.h.get_by_label("Extra request headers").scroll_to_me();
            w.steps(12);
            w.picture("3i-agent-end");
        }
        if *section == "Export" {
            // The example follows the kind of file that is chosen.
            w.h.get_by_role_and_label(Role::RadioButton, "CSV").click();
            w.steps(4);
            w.picture("3d-csv");
            assert!(w.h.query_by_label("Separator in CSV files").is_some());
            w.h.get_by_label("This is what you get").scroll_to_me();
            w.steps(12);
            w.picture("3d-example");
        }
    }
    // Each language has its flag.
    w.h.get_by_role_and_label(Role::ComboBox, "Language")
        .click();
    w.steps(3);
    w.picture("3c-languages");
    for name in [
        "Deutsch",
        "English",
        "Español",
        "Français",
        "Português (Brasil)",
        "Svenska",
        "Türkçe",
        "日本語",
        "한국어",
    ] {
        assert!(w.h.query_by_label(name).is_some(), "{name}");
    }
    w.key(Modifiers::NONE, Key::Escape);
    w.steps(2);
    // Resting on a check explains it in plain words.
    w.press("Checks");
    let (node, id) =
        w.h.get_all_by_role(Role::CheckBox)
            .find_map(|n| {
                let label = n.accesskit_node().label()?;
                let c = spidercraft_core::rules::CHECKS
                    .iter()
                    .find(|c| spidercraft_desktop::views::check_name(c.id) == label)?;
                Some((n, c.id))
            })
            .unwrap();
    node.hover();
    std::thread::sleep(Duration::from_millis(600));
    w.steps(8);
    w.picture("3b-check-help");
    let what = spidercraft_desktop::views::check_what(id);
    assert!(!what.is_empty());
    assert!(w.h.query_by_label_contains(what).is_some(), "{what}");
    w.press("Save");
    assert!(w.app().settings.is_none());
    assert_eq!(w.app().prefs.crawl.robots.mode, RobotsMode::Ignore);
    let speed = &w.app().prefs.crawl.speed;
    assert_eq!(
        (speed.concurrency, speed.max_requests_per_second),
        (20, None)
    );
    let agent = &w.app().prefs.crawl.request.user_agent;
    assert!(agent.contains("Googlebot"), "{agent}");
    let tidy = &w.app().prefs.crawl.rewrite;
    assert!(tidy.remove_parameters.contains(&"utm_source".to_string()));
    assert_eq!(tidy.regex_replace.len(), 1);
    assert!(w.app().prefs.crawl.exclude.is_empty());
    let found = &w.app().prefs.crawl.discovery;
    assert!(found.scripts.store && !found.scripts.crawl && found.images.crawl);
    assert!(!found.canonicals.store && !found.canonicals.crawl);
    assert!(w.h.query_by_label("robots.txt is off").is_some());

    w.crawl(&format!("http://127.0.0.1:{port}/"));
    assert_eq!(blocked(&w), 0);
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    assert!(
        w.listed()
            .iter()
            .any(|(u, s)| u.contains("/private/") && *s == Some(200))
    );
    // The last view compares the crawl with the one before: the blocked pages now answer.
    assert_eq!(View::ALL.last(), Some(&View::Changes));
    w.app_mut().table.show(View::Changes, Filter::None);
    w.wait(
        "the comparison",
        |a| matches!(&a.changes.found, Some(Ok(f)) if f.diff.is_some()),
    );
    w.steps(3);
    w.picture("4a-changes");
    let diff = match &w.app().changes.found {
        Some(Ok(f)) => f.diff.clone().unwrap(),
        other => panic!("{other:?}"),
    };
    assert!(
        diff.code
            .iter()
            .any(|c| c.url.contains("/private/") && c.now == "200"),
        "{:?}",
        diff.code
    );
    assert!(diff.checks.is_some(), "both crawls were checked");
    assert!(w.h.query_by_label("Changes since the last crawl").is_some());
    assert!(
        w.h.query_all_by_label_contains("Answer changed")
            .next()
            .is_some()
    );
    // A click on a card opens its list below it.
    let private = |w: &Window| {
        w.h.query_all_by_label_contains("/private/")
            .next()
            .is_some()
    };
    assert!(!private(&w), "the lists start closed");
    w.h.get_by_label(&format!("Answer changed: {}", diff.code.len()))
        .click();
    w.steps(3);
    assert!(private(&w), "the list of changed answers opened");
    w.picture("4b-changes-opened");
    // The list of changes can be saved, one row per change.
    assert!(w.h.query_by_label("Export…").is_some());
    let file = w.folder.join("changes.csv");
    let job = export::job(w.app(), Report::Changes).unwrap();
    let written = export::write(&job, &file).unwrap();
    let rows = diff.added.len()
        + diff.removed.len()
        + diff.code.len()
        + diff.title.len()
        + diff.indexable.len()
        + diff
            .checks
            .iter()
            .flatten()
            .map(|c| c.new.len() + c.fixed.len())
            .sum::<usize>();
    assert_eq!(written as usize, rows);
    let csv = std::fs::read_to_string(&file).unwrap();
    assert!(csv.lines().next().unwrap().contains("Before"), "{csv}");
    assert!(
        csv.contains("Answer changed") && csv.contains("/private/"),
        "{csv}"
    );
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    // Its source can be read now.
    let id = w.app().table.ids[0];
    w.app_mut().table.go_to(id);
    w.wait("details", |a| a.open.as_ref().unwrap().detail.is_some());
    let detail = w.app().open.as_ref().unwrap().detail.as_ref().unwrap();
    assert!(detail.source.as_deref().unwrap().contains("<html"));
    w.press("Source");
    w.picture("4-source");

    // A change that would not work can't be saved, and Cancel forgets it.
    w.press("Settings");
    w.press("Include or skip addresses");
    let field =
        w.h.get_all_by_role(Role::MultilineTextInput)
            .next()
            .expect("the first list");
    field.click();
    w.steps(2);
    w.type_text("(");
    assert!(
        w.h.get_by_role_and_label(Role::Button, "Save")
            .accesskit_node()
            .is_disabled()
    );
    w.picture("5-mistake");
    w.press("Cancel");
    assert!(w.app().prefs.crawl.include.is_empty());

    // The next start of the program has the same settings and knows both crawls.
    let folder = w.folder.clone();
    let prefs = w.app().prefs.clone();
    std::thread::sleep(Duration::from_millis(900));
    w.steps(2);
    let mut again = Window::reopen("settings", folder);
    assert_eq!(again.app().prefs, prefs);
    again.wait("the stored crawls", |a| stored(a) == Some(2));
    again.picture("6-welcome-back");
}

/// The rows of an exported file, with the first one.
fn read_back(file: &Path) -> Vec<Vec<String>> {
    if file.extension().is_some_and(|e| e == "xlsx") {
        let mut book: Xlsx<_> = open_workbook(file).unwrap();
        let range = book.worksheet_range_at(0).unwrap().unwrap();
        return range
            .rows()
            .map(|r| r.iter().map(Data::to_string).collect())
            .collect();
    }
    let text = std::fs::read_to_string(file).unwrap();
    // No cell in this test holds a comma, a quote or a line break.
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.split(',').map(str::to_string).collect())
        .collect()
}

#[test]
fn words_and_exports_from_the_lower_pane() {
    let port = site(50);
    let origin = format!("http://127.0.0.1:{port}");
    let mut w = Window::new("words", |p| p.crawl.content.save_source = true);

    // Write what to look for: one by hand, two from a list.
    w.press("Crawl settings");
    w.press("Page content");
    w.press("Find words and phrases");
    // An empty card is there from the start; nothing has to be added first.
    w.h.get_by_role_and_label(Role::TextInput, "Word or phrase")
        .click();
    w.steps(2);
    w.type_text("who we are");
    w.press("Add many…");
    w.h.get_by_role(Role::MultilineTextInput).click();
    w.steps(2);
    w.type_text("no such text anywhere\nhome");
    w.press("Add these");
    w.picture("1-settings");
    w.h.get_by_label("Remove all").scroll_to_me();
    w.steps(12);
    w.picture("1b-settings-end");
    w.press("Save");
    let finds: Vec<_> = w
        .app()
        .prefs
        .crawl
        .searches
        .iter()
        .map(|s| s.find.clone())
        .collect();
    assert_eq!(finds, ["who we are", "no such text anywhere", "home"]);
    // Each got a colour of its own.
    let hues: Vec<_> = w.app().prefs.crawl.searches.iter().map(|s| s.hue).collect();
    let mut different = hues.clone();
    different.sort();
    different.dedup();
    assert!(!hues.contains(&None) && different.len() == 3, "{hues:?}");
    assert_eq!(hues[0], Some(350), "pink comes first");

    w.crawl(&format!("{origin}/"));
    w.app_mut().table.show(View::Words, Filter::Search(0));
    w.settle();
    assert_eq!(w.listed(), [(format!("{origin}/about/"), Some(200))]);
    let around = |w: &Window| {
        w.h.query_all_by_label_contains("About us Who we are.")
            .count()
    };
    assert!(around(&w) > 0, "the text around the match is in the table");
    w.app_mut().table.show(View::Words, Filter::None);
    w.settle();
    let found = w.app().open.as_ref().unwrap().snapshot.overview.found;
    assert_eq!(w.app().table.ids.len() as u64, found);
    assert!(found > 10);
    w.picture("2-view");
    // Another colour shows at once, and is no reason to search again.
    assert_eq!(w.app().word_hues()[0], hues[0].unwrap());
    w.app_mut().prefs.crawl.searches[0].hue = Some(7);
    assert_eq!(w.app().word_hues()[0], 7);
    assert!(!w.app().words_outdated());

    // Everything in the lower pane, as it is on screen, in both kinds of files.
    let about = {
        let a = w.app();
        let store = Store::open(&a.open.as_ref().unwrap().path).unwrap();
        store.url_id(&format!("{origin}/about/")).unwrap().unwrap()
    };
    w.app_mut().table.go_to(about);
    w.wait("details", |a| {
        let d = a.open.as_ref().unwrap().detail.as_ref();
        d.is_some_and(|d| d.row.id == about)
    });
    let tab = w.h.get_all_by_role(Role::Button).rfind(|n| {
        let label = n.accesskit_node().label();
        label.is_some_and(|l| l.starts_with("Words and phrases ("))
    });
    tab.expect("the tab for words").click();
    w.steps(3);
    w.picture("3-words-tab");
    let export = |w: &Window, part, whose, broken_only, extension: &str| {
        let file = w.folder.join(format!("part.{extension}"));
        let report = Report::Of {
            part,
            whose,
            broken_only,
            leave: Default::default(),
        };
        let job = export::job(w.app(), report).unwrap();
        let rows = export::write(&job, &file).unwrap();
        let read = read_back(&file);
        assert_eq!(read.len() as u64, rows + 1, "{part:?}");
        read
    };
    for extension in ["xlsx", "csv"] {
        let d = w.app().open.as_ref().unwrap().detail.as_ref().unwrap();
        for (part, links) in [
            (Part::LinksIn, &d.links_in),
            (Part::LinksOut, &d.links_out),
            (Part::Images, &d.images),
        ] {
            let read = export(&w, part, Whose::This, false, extension);
            assert_eq!(read[0][..3], ["On the page", "Leads to", "Code"]);
            let on_screen: Vec<_> = links
                .0
                .iter()
                .map(|l| {
                    let code = l.target_status.map_or(String::new(), |s| s.to_string());
                    vec![l.source.clone(), l.target.clone(), code]
                })
                .collect();
            let saved: Vec<_> = read[1..].iter().map(|r| r[..3].to_vec()).collect();
            assert_eq!(saved, on_screen, "{part:?}");
        }
        assert!(d.links_in.1 > 0);
        let read = export(&w, Part::Headers, Whose::This, false, extension);
        assert_eq!(read[0], ["Address", "Response header", "Value"]);
        assert_eq!(read.len(), d.headers.len() + 1);
        assert!(read[1..].iter().zip(&d.headers).all(|(r, h)| r[1] == h.0));
        let read = export(&w, Part::Words, Whose::This, false, extension);
        let who = read.iter().find(|r| r[0] == "who we are").unwrap();
        assert_eq!(
            who[1..5],
            [&format!("{origin}/about/"), "Found", "1", "Who we are"]
        );
    }
    let d = w.app().open.as_ref().unwrap().detail.as_ref().unwrap();
    let read = export(&w, Part::Findings, Whose::This, false, "xlsx");
    assert_eq!(read.len(), d.findings.len() + 1);
    for ((id, _), r) in d.findings.iter().zip(&read[1..]) {
        assert_eq!(
            (&r[0], r[4].as_str()),
            (id, format!("{origin}/about/").as_str())
        );
    }
    let file = w.folder.join("page.html");
    let job = export::job(w.app(), Report::Source).unwrap();
    export::write(&job, &file).unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        *d.source.as_ref().unwrap()
    );

    // All links to every broken page at once.
    w.app_mut()
        .table
        .show(View::Responses, Filter::Class(Class::ClientError));
    w.settle();
    let broken: Vec<_> = w.listed().into_iter().map(|(u, _)| u).collect();
    assert!(broken.len() > 1);
    let all = export(&w, Part::LinksIn, Whose::View, false, "xlsx");
    assert!(broken.iter().all(|b| all[1..].iter().any(|r| r[1] == *b)));
    assert!(all[1..].iter().all(|r| broken.contains(&r[1])));
    w.app_mut().focus_address = false;
    w.h.get_all_by_label(&broken[0]).next().unwrap().click();
    w.settle();
    w.key(Modifiers::COMMAND, Key::A);
    assert_eq!(w.app().table.selected.len(), broken.len());
    assert_eq!(
        export(&w, Part::LinksIn, Whose::Selected, false, "xlsx"),
        all
    );
    w.press("Inlinks (1)");
    w.press("Export…");
    w.picture("4-export-several");
    let several = format!("The {} selected addresses", broken.len());
    assert!(w.appears(&several), "{several}");
    w.key(Modifiers::NONE, Key::Escape);

    // The menu at the top, with what can be exported for many addresses.
    w.press("Export");
    w.h.get_by_label_contains("For every address in this view")
        .hover();
    w.steps(4);
    w.picture("5-export-menu");
    w.key(Modifiers::NONE, Key::Escape);
    w.key(Modifiers::NONE, Key::Escape);

    // Other words: the pages were saved, so they can be searched without a new crawl.
    w.app_mut().prefs.crawl.searches.remove(2);
    w.app_mut().prefs.crawl.searches[1].missing = true;
    w.app_mut().table.show(View::Words, Filter::None);
    w.settle();
    w.picture("6-other-words");
    w.press("Search the saved pages");
    w.wait("the new search", |a| !a.searching && !a.words_outdated());
    w.settle();
    let o = &w.app().open.as_ref().unwrap().snapshot.overview;
    assert_eq!(o.searches.len(), 2);
    assert_eq!(o.searches[0].pages, 1);
    assert_eq!(o.searches[1].pages, o.found, "every page lacks it");
    assert_eq!(w.app().table.ids.len() as u64, o.found);
    w.picture("7-searched-again");
}

#[test]
fn a_crawl_without_words_explains_how() {
    let port = site(10);
    let mut w = Window::new("wordless", |p| {
        p.language = Language::Swedish;
        p.recent = vec!["https://a-rather-long-address.example/".into()];
    });
    // The addresses used before open inward, under the address field.
    w.press("Tidigare adresser");
    w.picture("0-recent");
    let button = w.h.get_by_label("Tidigare adresser").rect();
    let clear = w.h.get_by_label("Töm listan").rect();
    assert!(
        clear.right() <= button.right() + 1.0,
        "{clear:?} {button:?}"
    );
    w.key(Modifiers::NONE, Key::Escape);
    w.steps(2);
    w.app_mut().address = format!("http://127.0.0.1:{port}/about/");
    w.press("Starta");
    w.wait("the crawl to end", |a| {
        a.running.is_none() && a.open.as_ref().is_some_and(|o| o.snapshot.audit.is_some())
    });
    w.app_mut().table.show(View::Words, Filter::None);
    w.settle();
    w.picture("1-none");
    w.press("Välj ord och fraser …");
    w.picture("2-settings");
    assert!(
        w.h.query_by_role_and_label(Role::TextInput, "Ord eller fras")
            .is_some()
    );
}

#[test]
fn lists_stored_crawls_and_swedish() {
    let port = site(50);
    let mut w = Window::new("swedish", |p| {
        p.language = Language::Swedish;
        p.theme = Theme::Dark;
    });
    // The kind of crawl is chosen in the settings.
    assert!(
        w.h.query_by_label("Typ av crawl").is_none(),
        "not in the bar"
    );
    w.press("Inställningar för crawl");
    w.picture("0-scope");
    w.h.get_by_role_and_label(Role::RadioButton, "Adresslista")
        .click();
    w.steps(3);
    w.picture("0-kind");
    // The addresses are pasted right there.
    w.h.get_by_role_and_label(Role::MultilineTextInput, "Adresser att crawla")
        .click();
    w.steps(3);
    w.h.get_by_role_and_label(Role::MultilineTextInput, "Adresser att crawla")
        .type_text(&format!(
            "http://127.0.0.1:{port}/about/\nhttp://127.0.0.1:{port}/missing\nnot an address"
        ));
    w.steps(3);
    w.picture("0-pasted");
    assert!(w.h.query_by_label("Adresser: 2").is_some());
    w.press("Spara");
    assert_eq!(w.app().mode, spidercraft_desktop::app::Mode::List);
    w.press("Adresser: 2 …");
    w.picture("1-list");
    w.press("Crawla listan");
    w.wait("the crawl to end", |a| {
        a.running.is_none()
            && a.open.as_ref().is_some_and(|o| {
                o.snapshot.info.state == CrawlState::Finished && o.snapshot.audit.is_some()
            })
    });
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    assert!(w.app().table.ids.len() >= 2);
    let info = &w.app().open.as_ref().unwrap().snapshot.info;
    assert_eq!(info.mode, "list");
    w.picture("2-results");
    w.app_mut().table.show(View::Summary, Filter::None);
    w.steps(3);
    w.picture("3-summary");

    let path = w.app().open.as_ref().unwrap().path.clone();
    let file = w.folder.join("vy.csv");
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    let job = export::job(w.app(), export::Report::View).unwrap();
    export::write(&job, &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("\u{feff}Adress;Kod;Typ;"), "{text}");

    // The stored crawls are a page in the settings.
    w.press("Inställningar");
    w.press("Resultat");
    w.press("Sparade crawler");
    w.wait("the stored crawls", |a| stored(a) == Some(1));
    w.picture("4-crawls");
    // Each crawl is a row, which lights up under the pointer.
    w.h.get_all_by_role(Role::Button)
        .find(|n| {
            let label = n.accesskit_node().label();
            label.is_some_and(|l| l.starts_with("http://127.0.0.1"))
        })
        .expect("a row for the crawl")
        .hover();
    w.steps(3);
    w.picture("4-crawls-hover");
    w.press("Radera");
    w.steps(3);
    w.picture("4b-delete");
    assert!(path.exists(), "asks first");
    w.picture("5-ask");
    // The question lies over the settings, so its button comes last.
    let delete = |n: &egui_kittest::Node| n.accesskit_node().label().as_deref() == Some("Radera");
    assert_eq!(w.h.get_all_by_role(Role::Button).filter(delete).count(), 2);
    w.h.get_all_by_role(Role::Button)
        .rfind(delete)
        .unwrap()
        .click();
    w.steps(3);
    w.wait("the crawl to go away", |a| stored(a) == Some(0));
    assert!(!path.exists() && w.app().open.is_none());
    assert!(
        w.h.query_by_label("Radera alla").is_none(),
        "nothing to delete"
    );

    // All of them at once, also after a question. Cancelled first.
    for name in ["a", "b", "c"] {
        std::fs::write(path.with_file_name(format!("{name}.sqlite")), "not a crawl").unwrap();
    }
    w.app_mut().list_crawls();
    w.wait("three files", |a| stored(a) == Some(3));
    w.press("Radera alla");
    w.steps(3);
    w.picture("6-delete-all");
    assert!(w.h.query_by_label("Crawler: 3").is_some());
    w.press("Behåll dem");
    w.steps(3);
    assert_eq!(stored(w.app()), Some(3));
    w.press("Radera alla");
    w.steps(3);
    let all = |n: &egui_kittest::Node| n.accesskit_node().label().as_deref() == Some("Radera alla");
    w.h.get_all_by_role(Role::Button)
        .rfind(all)
        .unwrap()
        .click();
    w.wait("all crawls to go away", |a| stored(a) == Some(0));
    assert!(!path.with_file_name("a.sqlite").exists());
}

#[test]
fn pause_resume_stop_and_continue() {
    let port = site(2_000);
    // Slowed down, so that the crawl can't end by itself before it is stopped on a slow computer.
    let mut w = Window::new("steering", |p| {
        p.crawl.speed.max_requests_per_second = Some(200.0);
    });
    w.app_mut().address = format!("http://127.0.0.1:{port}/gen/");
    w.press("Start");
    w.wait("progress", |a| {
        a.running
            .as_ref()
            .is_some_and(|r| r.handle.progress().crawled > 60)
    });
    assert!(
        w.h.query_by_label("Crawl progress").is_some(),
        "the field fills"
    );
    w.press("Pause");
    w.wait("the pause", |a| {
        a.running.as_ref().unwrap().handle.progress().state == RunState::Paused
    });
    // The share done is written at the right end of the field.
    w.steps(2);
    let g = w.app().running.as_ref().unwrap().handle.progress();
    let share = g.crawled * 100 / (g.crawled + g.remaining);
    // Allowing for an answer that was on its way when the crawl paused.
    let near = (share.saturating_sub(1)..=share + 1)
        .any(|n| w.h.query_by_label(&format!("{n}%")).is_some());
    assert!(near, "{share}%");
    w.picture("0-field");
    let state = |w: &Window| {
        let p = w.app().running.as_ref().unwrap().handle.progress();
        (p.crawled, p.in_flight)
    };
    w.wait("requests on their way", |a| {
        a.running.as_ref().unwrap().handle.progress().in_flight == 0
    });
    let before = state(&w);
    for _ in 0..40 {
        w.h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(&w), before, "nothing is requested while paused");
    w.picture("1-paused");
    w.press("Resume");
    w.wait("more progress", |a| {
        a.running.as_ref().unwrap().handle.progress().crawled > before.0 + 30
    });
    w.press("Stop");
    w.wait("the end of the crawl", |a| {
        a.running.is_none() && a.open.as_ref().unwrap().snapshot.info.state != CrawlState::Running
    });
    let state = w.app().open.as_ref().unwrap().snapshot.info.state;
    assert_eq!(state, CrawlState::Stopped);
    let stopped = w.app().open.as_ref().unwrap().path.clone();
    w.press("Continue this crawl");
    w.wait("the end", |a| {
        a.running.is_none()
            && !a.starting
            && a.open.as_ref().unwrap().snapshot.info.state == CrawlState::Finished
    });
    w.settle();
    assert_eq!(w.app().open.as_ref().unwrap().path, stopped);
    let o = &w.app().open.as_ref().unwrap().snapshot.overview;
    assert_eq!(
        o.count(|_| true),
        2_004,
        "every page, an error page, a style sheet and the sitemap"
    );
}

#[test]
fn colours_and_assistants_in_the_settings() {
    let port = site(50);
    let mut w = Window::new("looks", |p| p.theme = Theme::Dark);
    w.crawl(&format!("http://127.0.0.1:{port}/"));
    assert_eq!(w.app().table.view, View::Summary);
    w.picture("1-summary");
    // A tall window shows the rings in the single column too.
    w.h.set_size(vec2(1360.0, 1900.0));
    w.steps(3);
    w.picture("1-rings");
    assert!(w.h.query_by_label("What was crawled").is_some());
    w.h.set_size(vec2(1360.0, 860.0));
    w.steps(3);
    // A WCAG level is explained like a check, with the checks it holds.
    w.app_mut()
        .actions
        .push(spidercraft_desktop::app::Action::Show(
            View::Accessibility,
            spidercraft_desktop::views::level_filter(spidercraft_core::rules::Wcag::A20),
        ));
    w.steps(4);
    w.picture("1b-level");
    assert!(w.h.query_by_label("Checks at this level").is_some());
    assert!(w.h.query_by_label("WCAG 2.0 level A").is_some());
    w.app_mut().table.show(View::Summary, Filter::None);
    w.app_mut().side.check = None;
    w.steps(3);
    let accent = |w: &Window, theme| w.app().ctx.style_of(theme).visuals.hyperlink_color;
    let dark = eframe::egui::Theme::Dark;
    let standard = accent(&w, dark);

    // Colours show at once, and Cancel takes them back.
    w.press("Settings");
    w.press("App");
    w.press("Language and appearance");
    w.picture("2-appearance");
    w.h.get_by_role_and_label(Role::RadioButton, "Purple")
        .scroll_to_me();
    w.steps(12);
    w.h.get_by_role_and_label(Role::RadioButton, "Purple")
        .click();
    w.steps(3);
    assert_ne!(accent(&w, dark), standard);
    assert_eq!(w.app().prefs.accent, None, "not saved yet");
    w.h.get_by_role_and_label(Role::RadioButton, "Light")
        .click();
    w.steps(3);
    assert!(!w.app().ctx.global_style().visuals.dark_mode);
    w.picture("3-light-purple");
    w.press("Cancel");
    w.steps(2);
    assert_eq!(accent(&w, dark), standard);
    assert!(w.app().ctx.global_style().visuals.dark_mode);

    // The strip gives any colour, with the pointer and with the keys.
    w.press("Settings");
    w.press("App");
    w.press("Language and appearance");
    // It lies below the fold.
    w.h.get_by_role_and_label(Role::Slider, "Any other color")
        .scroll_to_me();
    w.steps(20);
    w.h.get_by_role_and_label(Role::Slider, "Any other color")
        .click();
    w.steps(2);
    for _ in 0..3 {
        w.key(Modifiers::NONE, Key::ArrowRight);
    }
    w.picture("4-strip");
    w.press("Save");
    let hue = w.app().prefs.accent.expect("a colour of its own");
    assert!(
        (180..=195).contains(&hue),
        "the middle and three steps: {hue}"
    );
    w.steps(2);
    assert_ne!(accent(&w, dark), standard);
    w.picture("5-own-colour");

    // What an assistant needs, and what it may do.
    w.press("Settings");
    w.press("App");
    w.press("AI assistants (MCP)");
    w.picture("6-assistants");
    w.press("Copy the settings text");
    assert!(w.h.query_by_label("Copied").is_some());
    let text = spidercraft_desktop::assistant::settings_text();
    let text: serde_json::Value = serde_json::from_str(&text).unwrap();
    let server = &text["mcpServers"]["spidercraft"];
    assert!(Path::new(server["command"].as_str().unwrap()).is_file());
    assert_eq!(server["args"][0], "mcp");
    // Rows of two fields share the card's width.
    w.press("Fetching pages");
    w.press("User agent, headers, cookies");
    w.h.get_by_label("Add a header").scroll_to_me();
    w.steps(12);
    w.press("Add a header");
    w.h.get_by_label("Add a header").scroll_to_me();
    w.steps(12);
    w.picture("6b-header");
    let name = w.h.get_by_role_and_label(Role::TextInput, "Name").rect();
    assert!(name.width() > 150.0, "{name:?}");
    w.press("Password-protected sites");
    w.h.get_by_label("Add a login").scroll_to_me();
    w.steps(12);
    w.press("Add a login");
    w.steps(12);
    w.picture("6c-login");
    assert!(
        w.h.query_by_role_and_label(Role::PasswordInput, "Password")
            .is_some()
    );
    w.press("Cancel");

    // Every choice of what to crawl is explained beside the list.
    w.h.get_by_label("What the choices mean").hover();
    std::thread::sleep(Duration::from_millis(600));
    w.steps(8);
    w.picture("7-scope-help");
    assert!(
        w.h.query_by_label_contains("Only the page you write.")
            .is_some()
    );
    w.h.get_by_role_and_label(Role::ComboBox, "Where to crawl")
        .click();
    w.steps(3);
    w.picture("8-scopes");
    assert!(w.h.query_by_label("Exact URL").is_some());
    w.key(Modifiers::NONE, Key::Escape);

    // The smallest window still has room for every button.
    w.app_mut().prefs.language = Language::Swedish;
    w.h.set_size(vec2(860.0, 520.0));
    w.steps(4);
    w.picture("9-small");
    let field = address_field(&w);
    assert!(field.width() > 300.0, "{field:?}");
    let start = w.h.get_by_role_and_label(Role::Button, "Starta").rect();
    let field = address_field(&w);
    assert!(
        field.contains_rect(start.shrink(1.0)) || start.left() > field.left(),
        "{start:?}"
    );
    for label in ["Inställningar", "Exportera"] {
        let r = w.h.get_by_role_and_label(Role::Button, label).rect();
        assert!(r.left() >= 0.0 && r.right() <= 860.0, "{label}: {r:?}");
        assert!(r.height() >= 38.0, "{label}: {r:?}");
    }
}

#[test]
fn a_wide_window_has_the_summary_in_two_columns() {
    let port = site(10);
    let mut w = Window::new("wide", |p| p.theme = Theme::Dark);
    w.h.set_size(vec2(1900.0, 900.0));
    // The buttons move before they can be clicked.
    w.steps(3);
    w.crawl(&format!("http://127.0.0.1:{port}/"));
    w.picture("1-summary");
    let top = |label| w.h.get_by_label(label).rect();
    let (left, right) = (top("Site health"), top("Response codes"));
    assert_eq!(left.top(), right.top());
    assert!(right.left() > left.right());
    // The ring of answers is on the right and always names server errors.
    assert!(w.h.query_by_label("How the addresses answered").is_none());
    let errors = w.h.get_by_label_contains("Server error (5xx): 2").rect();
    assert!(errors.left() > left.right());
    // The new blocks: health, response times, titles and descriptions, and the crawl itself.
    for block in [
        "Broken addresses with the most links",
        "Response times",
        "Titles and descriptions",
        "About this crawl",
    ] {
        assert!(w.h.query_by_label(block).is_some(), "{block}");
    }
    assert!(w.h.query_by_label_contains("Site health: ").is_some());
    // A tall window, so that the rings further down can be clicked.
    w.h.set_size(vec2(1900.0, 2400.0));
    w.steps(3);
    w.picture("1b-summary-tall");
    let pages = w.h.get_by_label_contains("Pages read: 26 (");
    pages.click();
    w.settle();
    assert_eq!(
        w.app().table.filter,
        Filter::Content(spidercraft_store::Content::Page)
    );
    assert_eq!(w.app().table.ids.len(), 26);
    w.app_mut().table.show(View::Summary, Filter::None);
    w.steps(3);
    w.h.get_by_label_contains("Can be indexed: 23 (").hover();
    w.steps(3);
    w.picture("2-pointed");
    // Narrower windows: two columns of panels, then one, and nothing lies over anything else.
    for (width, name) in [(1360.0, "2b-two-columns"), (1000.0, "2c-one-column")] {
        w.h.set_size(vec2(width, 2400.0));
        w.steps(4);
        w.picture(name);
        let health = w.h.get_by_label("Site health").rect();
        let codes = w.h.get_by_label("Response codes").rect();
        if width > 1200.0 {
            assert!(
                codes.left() > health.right(),
                "{name}: {health:?} {codes:?}"
            );
        } else {
            assert!(codes.top() > health.top(), "{name}: {health:?} {codes:?}");
        }
    }
    // The health score explains itself in the panel on the right.
    w.h.set_size(vec2(1900.0, 1300.0));
    w.steps(4);
    w.h.get_by_label("How the score is counted").click();
    w.steps(4);
    assert_eq!(
        w.app().side.check.as_deref(),
        Some(spidercraft_desktop::findings::HEALTH)
    );
    assert!(w.h.query_by_label("What costs the most here").is_some());
    w.picture("2d-health-explained");
    // A right click on an address in the summary offers to open it in the web browser.
    w.h.get_all_by_label_contains("/missing.html, 1 page")
        .next()
        .expect("a broken address")
        .click_secondary();
    w.steps(3);
    assert!(w.h.query_by_label("Open in the web browser").is_some());
    assert!(w.h.query_by_label("Copy address").is_some());
    w.picture("2e-address-menu");
    w.h.key_press(eframe::egui::Key::Escape);
    w.steps(2);
    w.app_mut().side.check = None;
    w.h.set_size(vec2(1900.0, 900.0));
    w.steps(3);
    // A ring of the answers too.
    assert!(w.h.query_by_label("Response codes").is_some());
    assert!(w.h.query_by_label_contains("Working (2xx): 31 (").is_some());
    // The names of the cards say which addresses they count.
    for label in [
        "Addresses crawled: 47",
        "Broken addresses: 5",
        "Links to other websites: 3",
    ] {
        assert!(w.h.query_by_label(label).is_some(), "{label}");
    }
    // The card of high-priority findings counts kinds, which the panel on the right lists.
    w.app_mut().prefs.show_findings = false;
    w.app_mut().side.search = "nothing like it".into();
    w.steps(2);
    let high = w
        .app()
        .open
        .as_ref()
        .unwrap()
        .snapshot
        .checks
        .iter()
        .filter(|c| c.priority == "high" && c.urls > 0)
        .count();
    w.h.get_by_label(&format!("Serious problems: {high}"))
        .click();
    w.steps(3);
    assert!(w.app().prefs.show_findings && w.app().side.search.is_empty());
    assert!(w.app().side.point_at.is_some(), "the high priorities glow");
    // At the top of the first pulse.
    w.app_mut().side.point_at.as_mut().unwrap().since -= 0.45;
    w.steps(2);
    w.picture("2a-glow");
    assert_eq!(w.app().table.view, View::Summary);
    // With only the website's own addresses, the summary counts those alone.
    w.switch("Internal");
    w.steps(3);
    assert!(w.h.query_by_label_contains("(Internal)").is_some());
    assert!(w.h.query_by_label("Own addresses crawled: 44").is_some());
    assert!(w.h.query_by_label("Broken addresses: 5").is_some());
    assert!(
        w.h.query_by_label_contains("Links to other websites")
            .is_none()
    );
    w.picture("2b-only-internal");
    w.switch("External");
    w.steps(3);
    let cards: Vec<_> =
        w.h.get_all_by_role(Role::Button)
            .filter_map(|n| n.accesskit_node().label())
            .filter(|l| l.contains(": "))
            .collect();
    assert_eq!(w.app().prefs.side(), Side::External);
    assert!(
        cards.iter().any(|c| c == "Links to other websites: 3"),
        "{cards:?}"
    );
    assert!(w.h.query_by_label_contains("Indexable pages").is_none());
    w.picture("2c-only-external");
    w.switch("External");
    w.steps(3);
    assert!(w.h.query_by_label("Addresses crawled: 47").is_some());
    // Opening another crawl shows its address in the field.
    let path = w.app().open.as_ref().unwrap().path.clone();
    w.app_mut().address = "example.com".into();
    w.app_mut()
        .actions
        .push(spidercraft_desktop::app::Action::Open(path));
    w.wait("the crawl again", |a| a.address.contains("127.0.0.1"));
    assert_eq!(w.app().address, format!("http://127.0.0.1:{port}/"));
    // Room between the columns, and between the bars and the panel on the right.
    // The panel on the right lists the same finding; the summary's is the one furthest left.
    let finding =
        w.h.get_all_by_role(Role::Button)
            .filter(|n| {
                let label = n.accesskit_node().label();
                label.is_some_and(|l| l.contains("Page without encryption"))
            })
            .map(|n| n.rect())
            .min_by(|a, b| a.left().total_cmp(&b.left()))
            .expect("the first finding");
    assert!(
        right.left() - finding.right() >= 14.0,
        "{finding:?} {right:?}"
    );
    // The ring's legend has the same name; the bar is the one furthest right.
    let bar =
        w.h.get_all_by_label_contains("Working (2xx)")
            .map(|n| n.rect())
            .max_by(|a, b| a.right().total_cmp(&b.right()))
            .unwrap();
    let panel = w.h.get_by_role_and_label(Role::Button, "Findings").rect();
    assert!(panel.left() - bar.right() >= 30.0, "{bar:?} {panel:?}");

    // The panels slide away with the arrows on them, and come back the same way.
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    let hide = ["Hide the views", "Hide the findings", "Hide the details"];
    let show = ["Show the views", "Show the findings", "Show the details"];
    let was = w.h.get_by_label("Hide the views").rect();
    for label in hide {
        w.press(label);
    }
    w.wait("the panels to go", |a| {
        !a.prefs.show_views && !a.prefs.show_findings && !a.prefs.show_details
    });
    w.steps(40);
    w.picture("3-hidden");
    // The views come back from the same place at the bottom.
    let back = w.h.get_by_label("Show the views").rect();
    assert!(
        (back.center().y - was.center().y).abs() <= 4.0,
        "{was:?} {back:?}"
    );
    for (gone, there) in hide.into_iter().zip(show) {
        assert!(w.h.query_by_label(gone).is_none(), "{gone}");
        assert!(w.h.query_by_label(there).is_some(), "{there}");
    }
    for label in show {
        w.press(label);
    }
    w.wait("the panels to come back", |a| {
        a.prefs.show_views && a.prefs.show_findings && a.prefs.show_details
    });
    w.steps(40);
    w.picture("4-shown");
    for (there, gone) in hide.into_iter().zip(show) {
        assert!(w.h.query_by_label(there).is_some(), "{there}");
        assert!(w.h.query_by_label(gone).is_none(), "{gone}");
    }
}

#[test]
fn segments_label_filter_and_export() {
    use spidercraft_desktop::segments::{Field, Op, Rule, Segment};
    let port = site(10);
    let mut w = Window::new("segments", |p| {
        p.segments = vec![
            Segment {
                name: "Blog".into(),
                hue: 150,
                contains: "/blog/".into(),
                ..Default::default()
            },
            Segment {
                name: "Missing".into(),
                hue: 25,
                contains: r"missing\.(html|png)$".into(),
                pattern: true,
                ..Default::default()
            },
            // Chosen by rules on what was found: internal addresses that answered 400 or more.
            Segment {
                name: "Errors".into(),
                hue: 270,
                use_rules: true,
                groups: vec![vec![
                    Rule {
                        field: Field::Code,
                        op: Op::AtLeast,
                        value: "400".into(),
                        ..Default::default()
                    },
                    Rule {
                        field: Field::Internal,
                        op: Op::Is,
                        value: "yes".into(),
                        ..Default::default()
                    },
                ]],
                ..Default::default()
            },
        ];
    });
    w.crawl(&format!("http://127.0.0.1:{port}/"));
    // The summary has a ring of the segments.
    w.h.set_size(vec2(1360.0, 2300.0));
    w.steps(3);
    w.picture("1-summary");
    assert!(w.h.query_by_label_contains("Blog: 4 (").is_some());
    assert!(w.h.query_by_label_contains("Missing: 3 (").is_some());
    w.h.set_size(vec2(1360.0, 860.0));
    w.steps(3);

    // A view of their own, with a filter each and labels in every row.
    w.app_mut().table.show(View::Segments, Filter::Segment(0));
    w.settle();
    let blog = w.listed();
    assert_eq!(blog.len(), 4, "{blog:?}");
    assert!(blog.iter().all(|(u, _)| u.contains("/blog/")));
    w.picture("2-view");
    // The rules look at the response code, not the address.
    let errors: Vec<String> = Store::open(&w.app().open.as_ref().unwrap().path)
        .unwrap()
        .url_report()
        .unwrap()
        .into_iter()
        .filter(|r| r.is_internal && r.status.is_some_and(|c| c >= 400))
        .map(|r| r.url)
        .collect();
    assert!(errors.len() >= 3, "{errors:?}");
    w.app_mut().table.show(View::Segments, Filter::Segment(2));
    w.settle();
    let mut listed: Vec<String> = w.listed().into_iter().map(|(u, _)| u).collect();
    listed.sort();
    let mut wanted = errors.clone();
    wanted.sort();
    assert_eq!(listed, wanted);
    w.app_mut().table.show(View::All, Filter::None);
    w.settle();
    w.picture("3-labels");

    // Exports have them too.
    let file = w.folder.join("segments.csv");
    let job = export::job(w.app(), Report::View).unwrap();
    export::write(&job, &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let mut lines = text.lines();
    let header = lines.next().unwrap();
    assert!(header.contains("Address,Segments,"), "{header}");
    let post = lines.find(|l| l.contains("/blog/post-1.html")).unwrap();
    assert!(post.contains(",Blog,"), "{post}");
    let gone = lines
        .clone()
        .chain(text.lines())
        .find(|l| l.contains("/missing.html"))
        .unwrap();
    assert!(gone.contains(",\"Missing, Errors\","), "{gone}");

    // They are made in the settings, where a broken pattern is pointed out.
    w.press("Settings");
    w.press("Results");
    // The section, not the view behind the window.
    w.h.get_all_by_role(Role::Button)
        .rfind(|n| n.accesskit_node().label().as_deref() == Some("Segments"))
        .unwrap()
        .click();
    w.steps(3);
    w.picture("4-settings");
    let fields = |w: &Window, label: &str| {
        w.h.get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some(label))
            .count()
    };
    assert_eq!(fields(&w, "Name of the segment"), 3);
    let rules =
        w.h.get_all_by_role(Role::ComboBox)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("What the rule looks at"))
            .count();
    assert_eq!(rules, 2, "the rules of the third segment are shown");
    // The button and the new segment are further down than the window shows.
    w.scroll_down(eframe::egui::pos2(800.0, 450.0));
    w.press("Add a segment");
    w.scroll_down(eframe::egui::pos2(800.0, 450.0));
    // Only the cards in sight are counted; the new one has an empty name.
    let empty =
        w.h.get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Name of the segment"))
            .filter(|n| n.accesskit_node().value().unwrap_or_default().is_empty())
            .count();
    assert_eq!(empty, 1, "a new segment");
    let last = |w: &Window, label: &str| {
        w.h.get_all_by_role(Role::TextInput)
            .rfind(|n| n.accesskit_node().label().as_deref() == Some(label))
            .unwrap()
            .focus();
    };
    last(&w, "Address contains");
    w.steps(2);
    w.type_text("(");
    assert!(w.h.query_by_label_contains("needs a name").is_some());
    last(&w, "Name of the segment");
    w.steps(2);
    w.type_text("Shop");
    w.h.get_all_by_role(Role::CheckBox)
        .rfind(|n| n.accesskit_node().label().as_deref() == Some("Pattern"))
        .unwrap()
        .click();
    w.steps(3);
    w.picture("5-mistake");
    assert!(w.h.query_by_label_contains("“Shop”").is_some());
    // Rules instead of the address: what was written becomes the first rule.
    w.h.get_all_by_role(Role::CheckBox)
        .rfind(|n| n.accesskit_node().label().as_deref() == Some("Rules"))
        .unwrap()
        .click();
    w.steps(3);
    let combos =
        w.h.get_all_by_role(Role::ComboBox)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("What the rule looks at"))
            .count();
    assert_eq!(combos, 3, "two rules of Errors and the new one");
    w.picture("6-rules");
    // The facts a rule can look at are a list that can be searched.
    w.h.get_all_by_role(Role::ComboBox)
        .find(|n| n.accesskit_node().label().as_deref() == Some("What the rule looks at"))
        .unwrap()
        .click();
    w.steps(3);
    w.type_text("titl");
    w.steps(2);
    w.picture("7-facts");
    assert!(w.h.query_by_label("Title length").is_some());
    assert!(
        w.h.query_by_label("Path of the address").is_none(),
        "only what was looked for"
    );
    w.key(Modifiers::NONE, Key::Escape);
    // Any colour, from a strip of every hue.
    w.h.get_all_by_role(Role::RadioButton)
        .rfind(|n| n.accesskit_node().label().as_deref() == Some("Any other color"))
        .unwrap()
        .click();
    w.steps(3);
    w.picture("8-any-colour");
    assert!(
        w.h.query_by_role_and_label(Role::Slider, "Any other color")
            .is_some()
    );
    w.key(Modifiers::NONE, Key::Escape);
    w.press("Cancel");
    w.steps(2);
    assert_eq!(w.app().prefs.segments.len(), 3, "nothing saved");
}

#[test]
fn pictures_sitemap_and_menu_links() {
    use spidercraft_desktop::app::Action;
    use spidercraft_store::Leave;
    let port = site(10);
    // The AI view shows how the server answers AI crawlers only when asked to try them.
    let mut w = Window::new("pictures", |p| p.crawl.robots.try_ai_crawlers = true);
    let root = format!("http://127.0.0.1:{port}/");
    w.crawl(&root);
    assert!(
        !w.app()
            .notices
            .iter()
            .any(|n| n.text.contains("before some of the checks")),
        "a new crawl has every check"
    );
    let button = |w: &Window, starts: &str| {
        w.h.get_all_by_role(Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with(starts))
            })
            .unwrap_or_else(|| panic!("no button {starts}"))
            .rect()
    };

    // H3 and H4 have views of their own.
    assert!(
        w.h.query_all_by_label_contains("H3 headings")
            .next()
            .is_some()
    );
    assert!(
        w.h.query_all_by_label_contains("H4 headings")
            .next()
            .is_some()
    );

    // The explanation of a finding has headings in the accent colour.
    w.h.get_all_by_role(Role::Button)
        .filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.contains("Page without encryption"))
        })
        .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
        .click();
    w.steps(3);
    assert!(w.h.query_by_label("Why it matters").is_some());
    w.picture("0-explanation");

    // Links out, without those in the menu.
    w.app_mut().actions.push(Action::GoTo(root.clone()));
    w.wait("details", |a| {
        a.open
            .as_ref()
            .unwrap()
            .detail
            .as_ref()
            .is_some_and(|d| d.row.row.url == root)
    });
    let tab = button(&w, "Outlinks");
    w.h.get_all_by_role(Role::Button)
        .find(|n| n.rect() == tab)
        .unwrap()
        .click();
    w.steps(3);
    // Places and kinds are left out from one list, where several can be ticked.
    w.press("Leave out");
    w.h.get_by_role_and_label(Role::CheckBox, "Menu").click();
    w.steps(2);
    w.h.get_by_role_and_label(Role::CheckBox, "Style sheet")
        .click();
    w.steps(3);
    w.picture("1-links-out");
    assert_eq!(
        w.app().detail_state.leave,
        Leave::default().without_place("nav").without_kind("css")
    );
    // Places and kinds stand side by side, and the tab counts only the links that are kept.
    let menu = w.h.get_by_role_and_label(Role::CheckBox, "Menu").rect();
    assert!(
        w.h.get_all_by_label("Place").any(
            |n| n.rect().bottom() <= menu.top() && (n.rect().left() - menu.left()).abs() < 20.0
        ),
        "Place is the heading of the places"
    );
    let css =
        w.h.get_by_role_and_label(Role::CheckBox, "Style sheet")
            .rect();
    assert!(css.left() > menu.right(), "{menu:?} {css:?}");
    let d = w.app().open.as_ref().unwrap().detail.as_ref().unwrap();
    let kept = d
        .links_out
        .0
        .iter()
        .filter(|l| l.kind != "css" && l.position.as_deref() != Some("nav"))
        .count();
    assert!(kept < d.links_out.0.len(), "something is left out");
    let label = format!("Outlinks ({kept})");
    assert!(w.h.query_by_label(&label).is_some(), "{label}");
    w.key(Modifiers::NONE, Key::Escape);
    w.steps(2);
    // The choice is kept when another address is chosen, and counts for the links in too.
    w.app_mut()
        .actions
        .push(Action::GoTo(format!("{root}about/")));
    w.wait("other details", |a| {
        a.open
            .as_ref()
            .unwrap()
            .detail
            .as_ref()
            .is_some_and(|d| d.row.row.url.ends_with("/about/"))
    });
    assert_eq!(w.app().detail_state.leave.count(), 2);
    let tab = button(&w, "Inlinks");
    w.h.get_all_by_role(Role::Button)
        .find(|n| n.rect() == tab)
        .unwrap()
        .click();
    w.steps(3);
    w.picture("1b-links-in");
    assert!(w.h.query_by_label("Leave out (2)").is_some());
    // A right click on an address offers to copy, open or show it, and the other end of the link.
    w.h.get_all_by_role(Role::Link)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("http://127.0.0.1"))
        })
        .unwrap()
        .click_secondary();
    w.steps(3);
    w.picture("1c-link-menu");
    w.press("Show the address it points to");
    w.wait("the address it points to", |a| {
        a.open
            .as_ref()
            .unwrap()
            .detail
            .as_ref()
            .is_some_and(|d| d.row.row.url.ends_with("/about/"))
    });
    w.app_mut().actions.push(Action::GoTo(root.clone()));
    w.wait("details", |a| {
        a.open
            .as_ref()
            .unwrap()
            .detail
            .as_ref()
            .is_some_and(|d| d.row.row.url == root)
    });
    let rows = |w: &Window, leave: Leave| {
        let file = w.folder.join("links.csv");
        let report = Report::Of {
            part: Part::LinksOut,
            whose: Whose::This,
            broken_only: false,
            leave,
        };
        let job = export::job(w.app(), report).unwrap();
        export::write(&job, &file).unwrap();
        std::fs::read_to_string(&file).unwrap()
    };
    let all = rows(&w, Leave::default());
    let without = rows(&w, Leave::default().without_place("nav"));
    assert!(all.contains(",Menu,"), "{all}");
    assert!(!without.contains(",Menu,"), "{without}");
    assert_eq!(all.lines().count(), without.lines().count() + 1);

    // A picture is fetched while the pointer is over its address, and forgotten after.
    w.h.get_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Images ("))
        })
        .unwrap()
        .click();
    w.steps(3);
    let logo = |w: &Window| {
        w.h.get_all_by_role(Role::Link)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.ends_with("/images/logo.png"))
            })
            .unwrap()
            .rect()
    };
    // The preview shows once the pointer rests on the address.
    w.h.hover_at(logo(&w).center());
    w.steps(1);
    std::thread::sleep(Duration::from_millis(600));
    for _ in 0..200 {
        if w.app().detail_state.picture.ready().is_some() {
            break;
        }
        w.steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    w.picture("1e-picture");
    let hover = &w.app().detail_state.picture;
    assert_eq!(
        hover.ready(),
        Some((1, 1)),
        "{:?} {:?}",
        hover.url,
        hover.failed()
    );
    w.steps(2);
    w.picture("1e-picture");
    assert!(w.h.query_by_label("1 × 1 pixels").is_some());
    // Nothing of it is saved.
    assert!(
        !std::fs::read_dir(&w.folder).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("logo"))
    );
    w.h.hover_at(logo(&w).center() + vec2(0.0, 200.0));
    w.steps(3);
    assert!(w.app().detail_state.picture.url.is_none());
    assert!(w.app().detail_state.picture.shown.is_none());

    // Images show their alt texts, and not the columns only pages have.
    w.app_mut()
        .table
        .show(View::Internal, Filter::Content(Content::Image));
    w.settle();
    w.picture("1d-images");
    assert!(w.h.query_by_label("Alt text").is_some());
    assert!(w.h.query_by_label("Why not indexable").is_none());
    assert!(w.h.query_by_label("Words").is_none());
    assert!(
        w.h.query_all_by_label_contains("Logo").next().is_some(),
        "the alt text of the logo"
    );
    // In the list too, a picture's address shows the picture, and a right-click tells about it.
    // The row in the list, above the same address in the lower pane.
    let logo = |w: &Window| {
        w.h.query_all_by_label_contains("/images/logo.png")
            .map(|n| n.rect())
            .min_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap()
    };
    w.h.hover_at(logo(&w).center());
    w.steps(1);
    std::thread::sleep(Duration::from_millis(600));
    for _ in 0..200 {
        if w.app().detail_state.picture.ready().is_some() {
            break;
        }
        w.steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    w.steps(2);
    w.picture("1d-images-preview");
    assert_eq!(w.app().detail_state.picture.ready(), Some((1, 1)));
    assert!(w.h.query_by_label("1 × 1 pixels").is_some());
    let at = logo(&w).center();
    w.h.hover_at(at);
    w.h.event(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Secondary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    w.h.event(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Secondary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    w.steps(3);
    w.picture("1d-images-menu");
    assert!(w.h.query_by_label("Download the picture…").is_some());
    assert!(w.h.query_by_label("Kind: image/png").is_some());
    w.key(Modifiers::NONE, Key::Escape);
    w.h.hover_at(eframe::egui::pos2(5.0, 5.0));
    w.steps(3);
    assert!(w.app().detail_state.picture.url.is_none());

    // The AI view tells which AI crawlers may read the website and how the server answered them.
    w.app_mut().table.show(View::Ai, Filter::None);
    w.settle();
    w.picture("1f-ai");
    for text in [
        "AI crawlers",
        "GPTBot",
        "Claude-SearchBot",
        "Not found (optional)",
    ] {
        assert!(w.h.query_by_label(text).is_some(), "{text}");
    }
    // robots.txt keeps GPTBot out; the test site's firewall turns Claude-SearchBot away.
    assert!(w.h.query_by_label("Turned away (403)").is_some());
    assert!(w.h.query_all_by_label("Blocked").next().is_some());
    assert!(w.h.query_all_by_label("Answered 200").next().is_some());
    // Each of its checks lists the addresses it found.
    w.app_mut()
        .table
        .show(View::Ai, Filter::Check("ai.llms_txt_missing".into()));
    w.settle();
    assert_eq!(w.app().table.ids.len(), 1);

    // A view of headings lists only the pages that have one, until its "No H1" filter is chosen.
    w.app_mut().table.show(View::H1, Filter::None);
    w.settle();
    let h1 = |w: &Window| {
        let a = w.app();
        let store = Store::open(&a.open.as_ref().unwrap().path).unwrap();
        let rows = store.url_rows(&a.table.ids, &Filter::None).unwrap();
        rows.into_iter()
            .map(|r| r.row.h1.is_some_and(|h| !h.is_empty()))
            .collect::<Vec<_>>()
    };
    let with = h1(&w);
    assert!(
        !with.is_empty() && with.iter().all(|has| *has),
        "{with:?} {:?}",
        w.app().table.view
    );
    w.app_mut()
        .table
        .show(View::H1, Filter::Check("h1.missing".into()));
    w.settle();
    let without = h1(&w);
    assert!(without.iter().all(|has| !*has));

    // Pictures: a large button for each opens it in a window of its own.
    w.press("Visualization");
    w.picture("2-pictures");
    w.press("Link map");
    assert!(w.app().visual.window(), "a window of its own");
    w.wait("the addresses", |a| {
        a.open.as_ref().unwrap().site_map.is_some()
    });
    let mut rounds = 0;
    while !w.app().visual.settled() {
        w.steps(1);
        rounds += 1;
        assert!(rounds < 2000, "the map keeps moving");
    }
    w.steps(2);
    assert!(
        w.h.get_all_by_role(Role::Image)
            .any(|n| n.accesskit_node().label().as_deref() == Some("Link map"))
    );
    assert_eq!(
        w.app().visual.name_of(&root).as_deref(),
        Some("SpiderCraft test site"),
        "pages are named by their titles"
    );
    w.picture("3-window");
    // The link map leaves out links the same way as the lower pane: at first all but ordinary ones.
    let (leave, lines) = w.app().visual.left_out();
    assert_eq!(leave.count() as usize, Leave::KINDS.len() - 1);
    w.press(&format!("Leave out ({})", leave.count()));
    w.h.get_by_role_and_label(Role::CheckBox, "Redirect")
        .click();
    w.steps(2);
    w.picture("3-window-leave");
    w.key(Modifiers::NONE, Key::Escape);
    w.steps(4);
    let (after, more) = w.app().visual.left_out();
    let mut expected = leave;
    expected.set_kind(
        Leave::KINDS.iter().position(|k| *k == "redirect").unwrap(),
        false,
    );
    assert_eq!(after, expected);
    assert!(more > lines, "{lines:?} {more:?}: redirects are drawn too");

    // A dot is moved by dragging it, and stays where it is put; the picture stays where it was.
    let (from, _) = w.app().visual.dot(&root).expect("the start page is drawn");
    let about = format!("{root}about/");
    let (other, _) = w.app().visual.dot(&about).expect("another page");
    let before = w.app().visual.zoom();
    w.drag(from, vec2(90.0, 60.0));
    let (to, pinned) = w.app().visual.dot(&root).unwrap();
    assert!(pinned, "moved by hand");
    assert!(
        (to - (from + vec2(90.0, 60.0))).length() < 3.0,
        "{from:?} to {to:?}"
    );
    assert_eq!(w.app().visual.zoom(), before);
    // Only the dot moved, not the picture or the pages linked from it.
    w.steps(4);
    let (still, pinned) = w.app().visual.dot(&about).unwrap();
    assert!(
        (still - other).length() < 0.5 && !pinned,
        "{other:?} to {still:?}"
    );
    w.picture("3-moved");

    let before = w.app().visual.zoom();
    w.press("Zoom in");
    assert!(w.app().visual.zoom() > before * 1.5, "the button zooms in");
    w.h.get_by_role_and_label(Role::TextInput, "Find a page")
        .click();
    w.steps(2);
    w.type_text("Blog");
    w.key(Modifiers::NONE, Key::Enter);
    let found = w.app().visual.chosen().expect("a page is found");
    assert!(found.contains("/blog/"), "{found}");
    assert!(w.app().visual.zoom() >= 3.0, "and shown up close");
    w.picture("3-found");
    w.press("Show in the list");
    w.wait("the page in the list", |a| a.table.selected.len() == 1);
    let id = *w.app().table.selected.iter().next().unwrap();
    let store = Store::open(&w.app().open.as_ref().unwrap().path).unwrap();
    let rows = store.url_rows(&[id], &Filter::None).unwrap();
    assert_eq!(rows[0].row.url, found);
    w.app().visual.close_window();
    w.steps(3);
    w.press("Folder tree");
    assert!(w.app().visual.window());
    assert_eq!(
        w.app().visual.picture(),
        Some(spidercraft_desktop::visual::Picture::Folders)
    );
    w.steps(3);
    w.picture("4-folders");
    assert!(
        !w.app().visual.vertical(),
        "the tree grows to the right at first"
    );
    w.press("Down");
    assert!(w.app().visual.vertical());
    w.picture("4-folders-down");
    w.press("Across");
    assert!(!w.app().visual.vertical());
    w.app().visual.close_window();
    w.steps(3);

    // The sitemap: the pages that belong in it, as a list, as XML and as a file.
    w.press("Sitemap");
    w.steps(3);
    let store = Store::open(&w.app().open.as_ref().unwrap().path).unwrap();
    let map = store.site_map().unwrap();
    let pages: Vec<_> = map.sitemap_pages().map(|n| n.url.clone()).collect();
    assert!(!pages.is_empty());
    assert!(pages.iter().all(|u| !u.contains("missing")));
    let heading = format!("{} pages go in the sitemap", pages.len());
    for _ in 0..300 {
        if w.h.query_by_label(&heading).is_some() {
            break;
        }
        w.steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    w.picture("5-sitemap");
    assert!(w.h.query_by_label(&heading).is_some(), "{heading}");
    // Pressed again if the pane was still settling the first time.
    for _ in 0..3 {
        w.press("XML");
        if w.h.query_by_label("The sitemap as XML").is_some() {
            break;
        }
    }
    assert!(w.h.query_by_label("The sitemap as XML").is_some());
    w.picture("5-sitemap");
    let file = w.folder.join("sitemap.xml");
    let job = export::job(w.app(), Report::Sitemap).unwrap();
    let written = export::write(&job, &file).unwrap();
    let xml = std::fs::read_to_string(&file).unwrap();
    assert_eq!(written as usize, pages.len());
    assert_eq!(xml.matches("<loc>").count(), pages.len());
    assert!(xml.contains(&format!("<loc>{root}</loc>")), "{xml}");

    // The view of sharing tags says what it is for, and shows the tags in columns.
    w.app_mut().table.show(View::Sharing, Filter::None);
    w.settle();
    w.picture("5b-sharing");
    assert!(
        w.h.query_by_label_contains("shared on social media")
            .is_some()
    );
    assert!(w.h.query_by_label("Open Graph title").is_some());
    assert_eq!(
        w.app().open.as_ref().unwrap().snapshot.read_social,
        Some(true)
    );
    assert!(
        w.h.query_by_label_contains("Crawl the website again")
            .is_none()
    );

    // The settings' buttons are larger, on the right, Save furthest right.
    w.press("Settings");
    let (save, cancel, more) = (button(&w, "Save"), button(&w, "Cancel"), button(&w, "More"));
    assert!(save.left() > cancel.right() && cancel.left() > more.right());
    assert!(save.height() >= 34.0, "{save:?}");
    w.picture("6-settings");
    w.press("Cancel");
}

/// The goal for this version: 10,000 addresses with pause and resume, in a window that stays
/// quick. Slow without optimisation, so it is run with
/// `cargo test --release -p spidercraft-desktop -- --ignored`.
#[test]
#[ignore = "measures time; run it in release mode"]
fn ten_thousand_addresses_stay_quick() {
    let port = site(10_000);
    let mut w = Window::new("large", |p| p.crawl.speed.concurrency = 10);
    w.app_mut().address = format!("http://127.0.0.1:{port}/gen/");
    w.press("Start");
    w.wait("the crawl on screen", App::is_live);
    w.app_mut().table.show(View::All, Filter::None);
    w.wait("progress", |a| a.table.ids.len() > 100);
    let mut frames = Vec::new();
    let mut paused = false;
    let started = Instant::now();
    while w.app().running.is_some() {
        assert!(started.elapsed() < Duration::from_secs(300));
        let t = Instant::now();
        w.h.step();
        frames.push(t.elapsed());
        let crawled = w
            .app()
            .running
            .as_ref()
            .map_or(0, |r| r.handle.progress().crawled);
        if crawled > 4_000 && !paused {
            paused = true;
            w.press("Pause");
            w.wait("the pause", |a| {
                let p = a.running.as_ref().unwrap().handle.progress();
                p.state == RunState::Paused && p.in_flight == 0
            });
            w.press("Resume");
        }
        // Move about like a person would.
        if frames.len() % 10 == 0 {
            w.h.key_press(Key::PageDown);
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(paused);
    let took = started.elapsed();
    w.wait("the last reading", |a| {
        a.open.as_ref().unwrap().snapshot.info.state == CrawlState::Finished
    });
    w.settle();
    assert_eq!(w.app().table.ids.len(), 10_004);
    frames.sort();
    let at = |part: f64| frames[((frames.len() - 1) as f64 * part) as usize];
    println!(
        "{} frames in {took:.1?}: middle {:.1?}, 95 % under {:.1?}, 99 % under {:.1?}, longest {:.1?}",
        frames.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0)
    );
    let t = Instant::now();
    w.press("Inlinks");
    w.settle();
    println!(
        "sorting by links in: {:.1?} including the fixed waits",
        t.elapsed()
    );
    w.picture("1-done");
    assert!(at(0.95) < Duration::from_millis(33), "30 pictures a second");

    // A search looks through every text column, sharing tags and structured data included.
    let t = Instant::now();
    w.app_mut().table.search = "no such words".into();
    w.settle();
    let took = t.elapsed();
    println!("searching every column: {took:.1?} including the fixed waits");
    assert!(w.app().table.ids.is_empty());
    assert!(took < Duration::from_secs(5), "{took:?}");
    w.app_mut().table.search.clear();
    w.settle();
    assert_eq!(w.app().table.ids.len(), 10_004);

    // The link map of a large site comes to rest, and quickly.
    w.press("Visualization");
    w.press("Link map");
    w.wait("the addresses", |a| {
        a.open.as_ref().unwrap().site_map.is_some()
    });
    let t = Instant::now();
    while !w.app().visual.settled() {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "the map keeps moving"
        );
        w.steps(1);
    }
    println!("the link map came to rest in {:.1?}", t.elapsed());
    w.steps(2);
    w.picture("2-link-map");
}

/// The JavaScript settings, the view of a crawl that ran it, and of one that didn't.
#[test]
fn javascript_settings_and_view() {
    use spidercraft_desktop::app::Action;
    use spidercraft_desktop::settings::Section;
    if spidercraft_core::browser::find().is_none() {
        eprintln!("skipped: no Edge or Chrome on this computer");
        return;
    }
    let port = site(10);
    let mut w = Window::new("javascript", |p| p.crawl.javascript.wait_secs = 10);
    let root = format!("http://127.0.0.1:{port}/js/");
    w.crawl(&root);
    w.app_mut().table.show(View::JavaScript, Filter::None);
    w.settle();
    assert!(
        w.h.query_by_label("This crawl didn't run JavaScript")
            .is_some()
    );
    w.picture("1-not-run");
    w.app_mut()
        .actions
        .push(Action::OpenSettings(Section::JavaScript));
    w.steps(6);
    assert!(
        w.h.query_by_label_contains("Wait for a page at most")
            .is_none(),
        "shown once JavaScript is run"
    );
    w.picture("2a-settings-off");
    w.h.get_by_role_and_label(Role::CheckBox, "Run the JavaScript of pages")
        .click();
    w.steps(6);
    assert!(
        w.h.query_by_label_contains("Wait for a page at most")
            .is_some()
    );
    w.picture("2-settings");
    w.press("Save");
    w.steps(3);
    assert!(w.app().prefs.crawl.javascript.run);

    w.crawl(&root);
    let links = Filter::Check("javascript.links".into());
    w.app_mut().table.show(View::JavaScript, links);
    w.settle();
    assert_eq!(w.listed().len(), 1);
    w.picture("3-links");
    let gone = Filter::Check("response.external_not_found".into());
    w.app_mut().table.show(View::Responses, gone);
    w.settle();
    assert_eq!(w.listed().len(), 2);
    w.picture("4-external");
}

/// Settings are found by what they were called before, and the list reads well in every language.
#[test]
fn menu_of_the_settings_search_and_languages() {
    use spidercraft_desktop::app::Action;
    use spidercraft_desktop::settings::Section;
    let mut w = Window::new("menu", |_| {});
    w.press("Crawl settings");
    w.h.get_by_role_and_label(Role::TextInput, "Find a setting")
        .click();
    w.steps(2);
    w.type_text("word lists");
    w.steps(3);
    let shown = |w: &Window, name: &str| w.h.query_all_by_label(name).count() > 0;
    assert!(shown(&w, "Tracking parameters"));
    assert!(!shown(&w, "Requests per second"));
    w.picture("1-old-name");
    for _ in 0.."word lists".len() {
        w.key(Modifiers::NONE, Key::Backspace);
    }
    w.type_text("stored crawls");
    w.steps(3);
    // The button is named by its row; the first page behind the window has one too.
    w.h.get_all_by_role_and_label(Role::Button, "Saved crawls")
        .next_back()
        .unwrap()
        .click();
    w.steps(3);
    assert!(shown(&w, "No saved crawls"));
    w.picture("2-saved-crawls");
    w.press("Cancel");
    for l in Language::SHOWN {
        w.app_mut().prefs.language = l;
        for (n, s) in [Section::Filters, Section::Identity, Section::Words]
            .into_iter()
            .enumerate()
        {
            w.app_mut().settings = None;
            w.app_mut().actions.push(Action::OpenSettings(s));
            w.steps(4);
            w.picture(&format!("3-{l:?}-{n}"));
        }
    }
}

#[test]
fn phrases_follow_the_chosen_languages() {
    let mut w = Window::new("phrases", |_| {});
    let field = "Link texts that say nothing";
    let texts = |w: &Window| {
        let node = w.h.get_by_role_and_label(Role::MultilineTextInput, field);
        node.accesskit_node().value().unwrap_or_default()
    };
    let language = |w: &mut Window, name: &str| {
        w.h.get_by_role_and_label(Role::CheckBox, name).click();
        w.steps(3);
    };
    w.press("Crawl settings");
    w.press("Checks");
    w.press("Phrases and parameters");
    w.steps(3);
    w.picture("1-own-language");
    assert!(texts(&w).contains("read more") && !texts(&w).contains("läs mer"));
    language(&mut w, "Svenska");
    language(&mut w, "日本語");
    w.picture("2-three-languages");
    assert!(texts(&w).contains("läs mer") && texts(&w).contains("続きを読む"));
    language(&mut w, "English");
    assert!(!texts(&w).contains("read more") && texts(&w).contains("läs mer"));
    w.h.get_by_role_and_label(Role::MultilineTextInput, "Filler texts")
        .scroll_to_me();
    w.steps(12);
    w.picture("3-lists");
    w.press("Save");
    let checks = &w.app().prefs.crawl.checks;
    assert!(
        checks
            .soft_404_phrases
            .contains(&"sidan hittades inte".into())
    );
    assert!(!checks.soft_404_phrases.contains(&"page not found".into()));
}

#[test]
fn thresholds_have_plain_choices() {
    let mut w = Window::new("thresholds", |_| {});
    let choice = |w: &mut Window, name: &str| {
        // The page is still where it was scrolled to last time.
        w.h.get_by_role_and_label(Role::RadioButton, name)
            .scroll_to_me();
        w.steps(12);
        w.h.get_by_role_and_label(Role::RadioButton, name).click();
        w.steps(3);
    };
    w.press("Crawl settings");
    w.press("Checks");
    w.press("Thresholds");
    w.steps(3);
    w.picture("1-standard");
    choice(&mut w, "Strict");
    for (name, picture) in [
        ("Fewest words on a page", "2-strict"),
        ("Largest page", "3-end"),
    ] {
        w.h.get_all_by_label(name).next().unwrap().scroll_to_me();
        w.steps(12);
        w.picture(picture);
    }
    w.press("Save");
    assert_eq!(w.app().prefs.crawl.checks.thresholds.min_words, 300);

    // One's own keeps the numbers; the standard choice brings the standard ones back.
    w.press("Crawl settings");
    w.press("Checks");
    w.press("Thresholds");
    choice(&mut w, "My own");
    w.picture("4-own");
    choice(&mut w, "Standard");
    w.picture("5-standard-again");
    w.press("Save");
    let standard = spidercraft_core::rules::Thresholds::default();
    assert!(w.app().prefs.crawl.checks.thresholds == standard);
}

#[test]
fn checks_go_back_to_default() {
    let mut w = Window::new("checks", |_| {});
    let back = |w: &Window| {
        let buttons = w.h.get_all_by_role(Role::Button);
        let named = "Go back to the default checks";
        let found = buttons.into_iter().find(|b| {
            let node = b.accesskit_node();
            node.label().as_deref() == Some("Default") || node.label().as_deref() == Some(named)
        });
        let button = found.expect("the button");
        let on = !button.accesskit_node().is_disabled();
        button.click();
        on
    };
    w.press("Crawl settings");
    w.press("Checks");
    w.steps(3);
    assert!(!back(&w), "nothing to go back from");
    w.h.get_all_by_label("All off").next().unwrap().click();
    w.steps(3);
    w.picture("1-changed");
    assert!(back(&w));
    w.steps(3);
    w.picture("2-default");
    assert!(!back(&w), "all is as from the start");
    w.press("Save");
    assert!(w.app().prefs.crawl.checks.overrides.is_empty());
}
