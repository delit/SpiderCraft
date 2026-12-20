//! A small preview of an image while the pointer is over its address in the lower pane.
//!
//! The image is fetched only then, kept in memory only while the pointer stays, and never
//! written to disk or to the crawl. Only PNG and JPEG are decoded, with limits on size, since the
//! bytes come from the website and are untrusted.

use crate::app::{App, Event};
use crate::i18n::{fill, tr};
use crate::theme;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions, Ui};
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
}

pub enum Shown {
    Loading,
    Ready {
        texture: TextureHandle,
        width: u32,
        height: u32,
    },
    Failed(String),
}

#[derive(Default)]
pub struct Hover {
    /// The address under the pointer, while its preview is shown.
    pub url: Option<String>,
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
        } => {
            let size = texture.resolution_vec2();
            let scale = (PREVIEW_SIDE as f32 / size.x.max(size.y)).min(1.0);
            // Tiny images are drawn larger, so that something can be seen.
            let scale = if size.x.max(size.y) < 48.0 {
                48.0 / size.x.max(size.y)
            } else {
                scale
            };
            ui.add(egui::Image::new((texture.id(), size * scale)));
            ui.label(theme::muted(
                ui,
                fill(
                    tr("{width} × {height} pixels"),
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
    let config = app
        .open
        .as_ref()
        .and_then(|o| CrawlConfig::from_json(&o.snapshot.info.config_json).ok())
        .unwrap_or_default();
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
    let address = Url::parse(url).map_err(|e| e.to_string())?;
    if !matches!(address.scheme(), "http" | "https") {
        return Err(tr("No preview for this kind of address.").into());
    }
    let mut config = config.clone();
    // Ask for kinds that can be shown; servers that pick a format then send PNG or JPEG.
    config
        .request
        .headers
        .retain(|k, _| !k.eq_ignore_ascii_case("accept"));
    config.request.headers.insert(
        "accept".into(),
        "image/jpeg,image/png;q=0.9,image/*;q=0.5".into(),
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
        return Err(tr("The picture is too large for a preview.").into());
    }
    tokio::task::spawn_blocking(move || decode(&got.body))
        .await
        .map_err(|e| e.to_string())?
}

/// Decode PNG or JPEG bytes into a small image.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let no_preview = || tr("No preview for this kind of picture.").to_string();
    let format = image::guess_format(bytes).map_err(|_| no_preview())?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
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
        },
        Err(why) => Shown::Failed(why),
    });
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn only_png_and_jpeg_are_read() {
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
        assert!(decode(b"GIF89a....").is_err());
        assert!(decode(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_err());
        assert!(decode(b"\x89PNG\r\n\x1a\nbroken").is_err());
    }
}
