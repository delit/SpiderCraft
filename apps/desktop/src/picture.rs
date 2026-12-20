//! A small preview of an image while the pointer is over its address, in the list of
//! addresses or in the lower pane, and saving a picture where the user asks.
//!
//! For a preview the image is fetched only then, kept in memory only while the pointer stays,
//! and never written to disk or to the crawl. Only PNG, JPEG, GIF, WebP and SVG are decoded, with
//! limits on size, since the bytes come from the website and are untrusted; an animated picture
//! shows its first frame, and an SVG may not read anything outside itself.

use crate::app::{App, Event};
use crate::i18n::{fill, tr};
use crate::theme;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions, Ui};
use resvg::{tiny_skia, usvg};
use spidercraft_core::config::CrawlConfig;
use spidercraft_core::fetch::{self, RequestExtras};
use url::Url;

/// More than this is not read: no preview is worth a larger download.
const MAX_BYTES: u64 = 40 * 1024 * 1024;
/// Images larger than this in either direction are not decoded.
const MAX_SIDE: u32 = 20_000;
/// The longest side of the preview, in points.
pub const PREVIEW_SIDE: u32 = 420;
/// Redirects followed to reach the picture.
const MAX_REDIRECTS: usize = 5;

/// What came back for one address.
pub struct Loaded {
    /// Which request it answers, so that a late answer for another address is dropped.
    pub ask: u64,
    pub result: Result<Decoded, String>,
}

/// A decoded image, already made small.
pub struct Decoded {
    pub image: ColorImage,
    /// The size of the image itself, in pixels.
    pub width: u32,
    pub height: u32,
    /// Drawn from SVG, so its size is in points rather than pixels and it is sharp at any size.
    pub vector: bool,
}

pub enum Shown {
    Loading,
    Ready {
        texture: TextureHandle,
        width: u32,
        height: u32,
        vector: bool,
    },
    Failed(String),
}

#[derive(Default)]
pub struct Hover {
    /// The address under the pointer, while its preview is shown.
    pub url: Option<String>,
    /// The image address under the pointer this frame, wherever it is drawn. Collected while
    /// the window is drawn and handed to [`want`] once, so that one place doesn't forget what
    /// another shows.
    pub wanted: Option<String>,
    pub shown: Option<Shown>,
    ask: u64,
}

impl Hover {
    /// Why there is no picture, when it failed.
    pub fn failed(&self) -> Option<&str> {
        match &self.shown {
            Some(Shown::Failed(why)) => Some(why),
            _ => None,
        }
    }

    /// The image is ready and in memory.
    pub fn ready(&self) -> Option<(u32, u32)> {
        match &self.shown {
            Some(Shown::Ready { width, height, .. }) => Some((*width, *height)),
            _ => None,
        }
    }

    /// The size in pixels of this address's picture, if it has been fetched for a preview.
    pub fn size_of(&self, url: &str) -> Option<(u32, u32)> {
        self.ready().filter(|_| self.url.as_deref() == Some(url))
    }
}

/// The inside of the tooltip over an image address.
pub fn tooltip(ui: &mut Ui, hover: &Hover, url: &str) {
    let shown = match &hover.shown {
        Some(s) if hover.url.as_deref() == Some(url) => s,
        _ => &Shown::Loading,
    };
    match shown {
        Shown::Loading => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Loading the picture…"));
            });
        }
        Shown::Ready {
            texture,
            width,
            height,
            vector,
        } => {
            let size = texture.resolution_vec2();
            let scale = (PREVIEW_SIDE as f32 / size.x.max(size.y)).min(1.0);
            // Tiny images are drawn larger, so that something can be seen; drawings are shown
            // at a size that suits them, since they are sharp at any size.
            let scale = if *vector {
                let side = (*width).max(*height) as f32;
                side.clamp(96.0, PREVIEW_SIDE as f32) / size.x.max(size.y)
            } else if size.x.max(size.y) < 48.0 {
                48.0 / size.x.max(size.y)
            } else {
                scale
            };
            // A light, checked ground, so that dark or see-through pictures can be seen.
            let (rect, _) = ui.allocate_exact_size(size * scale, egui::Sense::hover());
            checks(ui, rect);
            egui::Image::new((texture.id(), size * scale)).paint_at(ui, rect);
            let text = if *vector {
                tr("SVG drawing, {width} × {height}")
            } else {
                tr("{width} × {height} pixels")
            };
            ui.label(theme::muted(
                ui,
                fill(
                    text,
                    &[
                        ("width", &width.to_string()),
                        ("height", &height.to_string()),
                    ],
                ),
            ));
        }
        Shown::Failed(why) => {
            ui.label(why.as_str());
        }
    }
}

/// A light chequered ground, as image editors draw under what is see-through.
fn checks(ui: &Ui, rect: egui::Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0, egui::Color32::from_gray(250));
    let cell = 8.0;
    let dark = egui::Color32::from_gray(228);
    let mut y = rect.top();
    let mut row = 0;
    while y < rect.bottom() {
        let mut x = rect.left() + if row % 2 == 0 { 0.0 } else { cell };
        while x < rect.right() {
            let r = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(cell, cell));
            painter.rect_filled(r.intersect(rect), 0, dark);
            x += cell * 2.0;
        }
        y += cell;
        row += 1;
    }
}

/// Whether an address is a picture, going by its kind or by the end of its name.
pub fn is_picture(url: &str, content_type: Option<&str>) -> bool {
    if let Some(kind) = content_type {
        return kind.trim().to_ascii_lowercase().starts_with("image/");
    }
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    [
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif", ".ico", ".bmp",
    ]
    .iter()
    .any(|end| path.ends_with(end))
}

/// The crawl's own settings, so that pictures are asked for as the crawl asked for pages.
fn config_of(app: &App) -> CrawlConfig {
    app.open
        .as_ref()
        .and_then(|o| CrawlConfig::from_json(&o.snapshot.info.config_json).ok())
        .unwrap_or_default()
}

/// A file name for saving a picture: the last part of its address, made safe.
fn file_name(url: &str) -> String {
    let last = Url::parse(url)
        .ok()
        .and_then(|u| {
            u.path_segments()
                .and_then(|mut s| s.next_back().map(str::to_string))
        })
        .unwrap_or_default();
    let last = percent_decode(&last);
    let safe: String = last
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let safe = safe.trim().trim_matches('.').to_string();
    if safe.is_empty() {
        "picture".into()
    } else {
        safe
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(Some(a)), Some(Some(b))) = (
                bytes.get(i + 1).map(|b| hex(*b)),
                bytes.get(i + 2).map(|b| hex(*b)),
            )
        {
            out.push((a * 16 + b) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ask where to save a picture, then fetch it and write it there as it came.
pub fn download(app: &mut App, url: String) {
    let config = config_of(app);
    let dialog = rfd::AsyncFileDialog::new()
        .set_file_name(file_name(&url))
        .save_file();
    app.jobs.with_file(dialog, move |path| {
        let fetched = tokio::runtime::Handle::current().block_on(fetch_picture(&config, &url));
        let result = fetched.and_then(|bytes| {
            std::fs::write(&path, bytes)
                .map(|()| path)
                .map_err(|e| e.to_string())
        });
        Event::PictureSaved(result)
    });
}

/// Start fetching the image under the pointer, or forget the one that no longer is.
pub fn want(app: &mut App, hovered: Option<String>) {
    let Some(url) = hovered else {
        // The texture is freed with the handle.
        if app.detail_state.picture.url.is_some() {
            app.detail_state.picture.url = None;
            app.detail_state.picture.shown = None;
        }
        return;
    };
    let hover = &mut app.detail_state.picture;
    if hover.url.as_deref() == Some(url.as_str()) {
        return;
    }
    hover.ask += 1;
    hover.url = Some(url.clone());
    hover.shown = Some(Shown::Loading);
    let ask = hover.ask;
    let config = config_of(app);
    app.jobs.fetch(async move {
        let result = load(&config, &url).await;
        Event::Picture(Loaded { ask, result })
    });
}

fn extras_for<'a>(e: &RequestExtras<'a>) -> RequestExtras<'a> {
    RequestExtras {
        cookie: e.cookie,
        basic_auth: e.basic_auth,
    }
}

async fn load(config: &CrawlConfig, url: &str) -> Result<Decoded, String> {
    let bytes = fetch_picture(config, url).await?;
    tokio::task::spawn_blocking(move || decode(&bytes))
        .await
        .map_err(|e| e.to_string())?
}

/// The bytes of a picture, following redirects.
async fn fetch_picture(config: &CrawlConfig, url: &str) -> Result<Vec<u8>, String> {
    let address = Url::parse(url).map_err(|e| e.to_string())?;
    if !matches!(address.scheme(), "http" | "https") {
        return Err(tr("No preview for this kind of address.").into());
    }
    let mut config = config.clone();
    // Ask for kinds that can be shown; servers that pick a format then send one of them.
    config
        .request
        .headers
        .retain(|k, _| !k.eq_ignore_ascii_case("accept"));
    config.request.headers.insert(
        "accept".into(),
        "image/webp,image/jpeg,image/png;q=0.9,image/gif;q=0.9,image/svg+xml;q=0.8,image/*;q=0.5"
            .into(),
    );
    let client = fetch::build_client(&config).map_err(|e| format!("{e:#}"))?;
    let extras = RequestExtras {
        cookie: None,
        basic_auth: None,
    };
    let mut address = address;
    let mut redirects = 0;
    let got = loop {
        let got = fetch::fetch(&client, &address, MAX_BYTES, extras_for(&extras))
            .await
            .map_err(|f| f.detail)?;
        // Pictures on other servers often send the browser on to where they are.
        let next = (300..400).contains(&got.status).then(|| {
            got.headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("location"))
                .and_then(|(_, v)| address.join(v).ok())
        });
        match next {
            Some(Some(to))
                if redirects < MAX_REDIRECTS && matches!(to.scheme(), "http" | "https") =>
            {
                redirects += 1;
                address = to;
            }
            _ => break got,
        }
    };
    if got.status >= 400 {
        return Err(fill(
            tr("The picture could not be fetched (code {code})."),
            &[("code", &got.status.to_string())],
        ));
    }
    if got.truncated {
        return Err(fill(
            tr("The picture is larger than {size}."),
            &[("size", &crate::i18n::size(MAX_BYTES))],
        ));
    }
    Ok(got.body)
}

/// Decode PNG, JPEG, GIF, WebP or SVG bytes into a small image.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    if is_svg(bytes) {
        return decode_svg(bytes);
    }
    let no_preview = || tr("No preview for this kind of picture.").to_string();
    let format = image::guess_format(bytes).map_err(|_| no_preview())?;
    use image::ImageFormat::{Gif, Jpeg, Png, WebP};
    if !matches!(format, Png | Jpeg | Gif | WebP) {
        return Err(no_preview());
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let full = reader
        .decode()
        .map_err(|_| tr("The picture could not be read.").to_string())?;
    let (width, height) = (full.width(), full.height());
    let small = if width.max(height) > PREVIEW_SIDE * 2 {
        full.thumbnail(PREVIEW_SIDE * 2, PREVIEW_SIDE * 2)
    } else {
        full
    };
    let rgba = small.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(Decoded {
        image: ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
        width,
        height,
        vector: false,
    })
}

/// SVG is text: it starts, after an XML declaration, comments or a doctype, with `<svg`.
fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let head = String::from_utf8_lossy(head);
    let head = head.trim_start_matches('\u{feff}').trim_start();
    head.starts_with('<') && head.contains("<svg")
}

/// Larger SVG files are not drawn: no icon or illustration needs this much.
const MAX_SVG_BYTES: usize = 8 * 1024 * 1024;

/// The fonts of the computer, for text in SVG pictures; looked up the first time text needs
/// them.
static FONTS: std::sync::LazyLock<usvg::FontdbResolver> =
    std::sync::LazyLock::new(usvg::FontdbResolver::system);

/// Draw an SVG picture. It may not read anything outside itself: pictures it refers to by a
/// path or an address are left out, and only those inside it, as data, are drawn.
fn decode_svg(bytes: &[u8]) -> Result<Decoded, String> {
    if bytes.len() > MAX_SVG_BYTES {
        return Err(tr("The picture is too large for a preview.").into());
    }
    let unreadable = || tr("The picture could not be read.").to_string();
    let options = usvg::Options::default();
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: &*FONTS,
    };
    let tree = usvg::Tree::from_data(bytes, &options, &resolvers).map_err(|_| unreadable())?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return Err(unreadable());
    }
    // Drawn as sharp as the preview can show it, however small or large it says it is.
    let longest = w.max(h);
    let scale = (PREVIEW_SIDE * 2) as f32 / longest;
    let (pw, ph) = (
        ((w * scale).round() as u32).clamp(1, PREVIEW_SIDE * 2),
        ((h * scale).round() as u32).clamp(1, PREVIEW_SIDE * 2),
    );
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or_else(unreadable)?;
    let transform = tiny_skia::Transform::from_scale(pw as f32 / w, ph as f32 / h);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Ok(Decoded {
        image: ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pixmap.data()),
        width: w.round().max(1.0) as u32,
        height: h.round().max(1.0) as u32,
        vector: true,
    })
}

/// Note what came back from the background, if it is still wanted.
pub fn take(app: &mut App, loaded: Loaded) {
    let hover = &mut app.detail_state.picture;
    if loaded.ask != hover.ask || hover.url.is_none() {
        return;
    }
    hover.shown = Some(match loaded.result {
        Ok(d) => Shown::Ready {
            texture: app
                .ctx
                .load_texture("hover-picture", d.image, TextureOptions::LINEAR),
            width: d.width,
            height: d.height,
            vector: d.vector,
        },
        Err(why) => Shown::Failed(why),
    });
}

#[cfg(test)]
mod tests {
    use super::{decode, file_name, is_picture};

    #[test]
    fn png_jpeg_gif_webp_and_svg_are_read() {
        let mut png = Vec::new();
        image::RgbaImage::new(600, 300)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let d = decode(&png).unwrap();
        assert_eq!((d.width, d.height), (600, 300));
        assert_eq!(d.image.resolution(), [600, 300], "small enough already");
        let mut big = Vec::new();
        image::RgbaImage::new(3000, 1500)
            .write_to(&mut std::io::Cursor::new(&mut big), image::ImageFormat::Png)
            .unwrap();
        let d = decode(&big).unwrap();
        assert_eq!((d.width, d.height), (3000, 1500));
        assert_eq!(d.image.resolution(), [840, 420], "made small");
        for format in [image::ImageFormat::Gif, image::ImageFormat::WebP] {
            let mut bytes = Vec::new();
            image::RgbaImage::from_pixel(30, 20, image::Rgba([0, 200, 0, 255]))
                .write_to(&mut std::io::Cursor::new(&mut bytes), format)
                .unwrap();
            let d = decode(&bytes).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!((d.width, d.height), (30, 20), "{format:?}");
            assert_eq!(d.image.pixels()[0].g(), 200, "{format:?}");
        }
        assert!(decode(b"GIF89a....").is_err());
        assert!(decode(b"BM......").is_err(), "other kinds are not read");
        assert!(decode(b"\x89PNG\r\n\x1a\nbroken").is_err());
    }

    #[test]
    fn an_svg_is_drawn_sharp_and_reads_nothing_outside_itself() {
        let svg = br#"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="24" height="12" viewBox="0 0 24 12">
  <rect width="24" height="12" fill="red"/>
</svg>"#;
        let d = decode(svg).unwrap();
        assert!(d.vector);
        assert_eq!((d.width, d.height), (24, 12));
        assert_eq!(
            d.image.resolution(),
            [840, 420],
            "drawn large enough to be sharp"
        );
        assert_eq!(d.image.pixels()[0], eframe::egui::Color32::RED);
        // A picture it refers to on the computer is not read.
        let path = std::env::temp_dir().join("spidercraft-secret.png");
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, &png).unwrap();
        let outside = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="{}"/></svg>"#,
            path.display()
        );
        let d = decode(outside.as_bytes()).unwrap();
        assert!(d.image.pixels().iter().all(|p| p.a() == 0), "nothing drawn");
        let _ = std::fs::remove_file(path);
        assert!(decode(b"<svg").is_err());
        assert!(decode(b"<html><body>no</body></html>").is_err());
    }

    #[test]
    fn pictures_are_known_and_named_safely() {
        assert!(is_picture("https://a.se/x.webp?v=2", None));
        assert!(is_picture("https://a.se/x", Some("image/gif")));
        assert!(!is_picture("https://a.se/x.png", Some("text/html")));
        assert_eq!(file_name("https://a.se/bilder/h%C3%A4st.webp"), "häst.webp");
        assert_eq!(file_name("https://a.se/a%2F..%5Cb.png"), "a_.._b.png");
        assert_eq!(file_name("https://a.se/"), "picture");
    }
}
