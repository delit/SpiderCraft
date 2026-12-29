//! Colours, fonts and small drawing helpers.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Response,
    RichText, Sense, Stroke, TextStyle, Ui, Visuals, vec2,
};
use spidercraft_store::Class;
use std::sync::Arc;

/// Colours that egui's own style has no place for.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub accent: Color32,
    pub on_accent: Color32,
    pub tint: Color32,
    pub line: Color32,
    pub text: Color32,
    /// Headings, which stand out from the text around them.
    pub title: Color32,
    pub muted: Color32,
    pub panel: Color32,
    pub sheet: Color32,
    pub good: Color32,
    pub notice: Color32,
    pub bad: Color32,
    pub severe: Color32,
    pub dim: Color32,
}

const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(0x1d, 0x5c, 0x86),
    on_accent: Color32::WHITE,
    tint: Color32::from_rgb(0xd8, 0xe8, 0xf3),
    line: Color32::from_rgb(0xd9, 0xdf, 0xe5),
    text: Color32::from_rgb(0x1a, 0x23, 0x2c),
    title: Color32::from_rgb(0x08, 0x0d, 0x12),
    muted: Color32::from_rgb(0x56, 0x63, 0x70),
    panel: Color32::from_rgb(0xf3, 0xf5, 0xf8),
    sheet: Color32::WHITE,
    good: Color32::from_rgb(0x2c, 0x7d, 0x55),
    notice: Color32::from_rgb(0xa8, 0x66, 0x0a),
    bad: Color32::from_rgb(0xc0, 0x3a, 0x2f),
    severe: Color32::from_rgb(0x84, 0x27, 0x5e),
    dim: Color32::from_rgb(0x8a, 0x96, 0xa3),
};

const DARK: Palette = Palette {
    accent: Color32::from_rgb(0x74, 0xb4, 0xdf),
    on_accent: Color32::from_rgb(0x0d, 0x1b, 0x26),
    tint: Color32::from_rgb(0x21, 0x3d, 0x52),
    line: Color32::from_rgb(0x30, 0x38, 0x41),
    text: Color32::from_rgb(0xe4, 0xe9, 0xee),
    title: Color32::WHITE,
    muted: Color32::from_rgb(0xa0, 0xac, 0xb8),
    panel: Color32::from_rgb(0x18, 0x1c, 0x21),
    sheet: Color32::from_rgb(0x11, 0x14, 0x18),
    good: Color32::from_rgb(0x66, 0xc3, 0x95),
    notice: Color32::from_rgb(0xe2, 0xac, 0x55),
    bad: Color32::from_rgb(0xee, 0x82, 0x78),
    severe: Color32::from_rgb(0xd6, 0x86, 0xb8),
    dim: Color32::from_rgb(0x78, 0x84, 0x91),
};

/// The colours in use here. The accent is read from the style, where [`set_accent`] put it.
pub fn palette(ui: &Ui) -> Palette {
    let v = ui.visuals();
    Palette {
        accent: v.hyperlink_color,
        tint: v.selection.bg_fill,
        ..if v.dark_mode { DARK } else { LIGHT }
    }
}

/// The hue of the standard accent colour, in degrees.
pub const STANDARD_HUE: u16 = 243;

/// A colour with a given lightness, as the eye sees it, and as much colour as asked for and a
/// screen can show. The same lightness gives every hue the same contrast to the text on it.
/// (The OKLCH colour space; <https://bottosson.github.io/posts/oklab/>.)
fn shade(lightness: f32, chroma: f32, hue: u16) -> Color32 {
    let (sin, cos) = f32::from(hue).to_radians().sin_cos();
    let mut chroma = chroma;
    loop {
        let (a, b) = (chroma * cos, chroma * sin);
        let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let rgb = [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ];
        if chroma <= 0.0 || rgb.iter().all(|c| (-0.000_5..=1.000_5).contains(c)) {
            let [r, g, b] = rgb.map(|c| c.clamp(0.0, 1.0));
            return egui::Rgba::from_rgb(r, g, b).into();
        }
        chroma -= 0.004;
    }
}

/// The colours of the light or the dark window with this accent; `None` is the standard one.
pub fn with_accent(dark: bool, hue: Option<u16>) -> Palette {
    let base = if dark { DARK } else { LIGHT };
    let Some(hue) = hue else { return base };
    let (accent, tint) = if dark {
        (shade(0.75, 0.13, hue), shade(0.35, 0.06, hue))
    } else {
        (shade(0.46, 0.14, hue), shade(0.92, 0.04, hue))
    };
    Palette {
        accent,
        tint,
        ..base
    }
}

/// Use this accent colour in the whole window.
pub fn set_accent(ctx: &egui::Context, hue: Option<u16>) {
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        ctx.set_visuals_of(theme, visuals(&with_accent(dark, hue), dark));
    }
}

pub fn class_color(p: &Palette, c: Class) -> Color32 {
    match c {
        Class::Ok => p.good,
        Class::Redirect => p.notice,
        Class::ClientError => p.bad,
        Class::ServerError => p.severe,
        Class::NoResponse => p.text,
        Class::Blocked => p.dim,
    }
}

pub fn priority_color(p: &Palette, priority: &str) -> Color32 {
    match priority {
        "high" => p.bad,
        "medium" => p.notice,
        _ => p.dim,
    }
}

/// Where the computer keeps its fonts, the interface fonts to use from there (none on a Mac or
/// Linux, where the built-in ones are kept), and the fonts with Japanese and Korean letters, the first
/// found of each. The fonts are read from the system, not shipped with the program.
struct SystemFonts {
    folder: std::path::PathBuf,
    interface: &'static [(&'static str, &'static str)],
    japanese: &'static [&'static str],
    korean: &'static [&'static str],
}

fn system_fonts() -> Option<SystemFonts> {
    if cfg!(target_os = "macos") {
        return Some(SystemFonts {
            folder: "/System/Library/Fonts".into(),
            interface: &[],
            japanese: &[
                "\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af} W3.ttc",
                "Supplemental/Arial Unicode.ttf",
            ],
            korean: &[
                "AppleSDGothicNeo.ttc",
                "Supplemental/AppleGothic.ttf",
                "Supplemental/Arial Unicode.ttf",
            ],
        });
    }
    if cfg!(target_os = "linux") {
        // Noto Sans CJK has both kinds of letters; each family of Linux puts it elsewhere.
        const CJK: [&str; 4] = [
            "opentype/noto/NotoSansCJK-Regular.ttc",
            "google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
            "google-noto-cjk/NotoSansCJK-Regular.ttc",
            "noto-cjk/NotoSansCJK-Regular.ttc",
        ];
        return Some(SystemFonts {
            folder: "/usr/share/fonts".into(),
            interface: &[],
            japanese: &[
                CJK[0],
                CJK[1],
                CJK[2],
                CJK[3],
                "truetype/droid/DroidSansFallbackFull.ttf",
            ],
            korean: &[
                CJK[0],
                CJK[1],
                CJK[2],
                CJK[3],
                "truetype/nanum/NanumGothic.ttf",
                "truetype/droid/DroidSansFallbackFull.ttf",
            ],
        });
    }
    let windows = std::env::var_os("WINDIR")?;
    Some(SystemFonts {
        folder: std::path::PathBuf::from(windows).join("Fonts"),
        interface: &[
            ("ui", "segoeui.ttf"),
            ("ui-bold", "seguisb.ttf"),
            ("code", "consola.ttf"),
        ],
        japanese: &["YuGothM.ttc", "msgothic.ttc"],
        korean: &["malgun.ttf"],
    })
}

/// Use the computer's own interface font where we know where it is. The built-in fonts stay as
/// a fallback. True if a bold font was found too.
fn fonts() -> Option<(FontDefinitions, bool)> {
    let system = system_fonts()?;
    let folder = &system.folder;
    let mut fonts = FontDefinitions::default();
    for (name, file) in system.interface {
        let family = match *name {
            "ui" => FontFamily::Proportional,
            "ui-bold" => FontFamily::Name("bold".into()),
            _ => FontFamily::Monospace,
        };
        // All or none: a mix of the computer's fonts and the built-in ones looks wrong.
        let data = std::fs::read(folder.join(file)).ok()?;
        fonts
            .font_data
            .insert((*name).into(), Arc::new(FontData::from_owned(data)));
        let fallback = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .entry(family)
            .or_insert(fallback)
            .insert(0, (*name).into());
    }
    let bold = fonts
        .families
        .contains_key(&FontFamily::Name("bold".into()));
    // Japanese and Korean letters are not in the interface font. The first font found for
    // each comes after the others, so it is only used for the letters they lack: in the
    // interface in those languages, and on crawled pages in any language.
    for (name, files) in [("japanese", system.japanese), ("korean", system.korean)] {
        let Some(data) = files
            .iter()
            .find_map(|f| std::fs::read(folder.join(f)).ok())
        else {
            continue;
        };
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_owned(data)));
        for family in fonts.families.values_mut() {
            family.push(name.into());
        }
    }
    Some((fonts, bold))
}

fn visuals(p: &Palette, dark: bool) -> Visuals {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let radius = CornerRadius::same(5);
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = p.sheet;
    v.faint_bg_color = p.sheet.lerp_to_gamma(p.panel, 0.6);
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.notice;
    v.error_fg_color = p.bad;
    v.weak_text_color = Some(p.muted);
    v.selection.bg_fill = p.tint;
    v.selection.stroke = Stroke::new(1.0, if dark { p.text } else { p.accent });
    for (w, fill, line, text) in [
        (&mut v.widgets.noninteractive, p.panel, p.line, p.text),
        (&mut v.widgets.inactive, p.sheet, p.line, p.text),
        (&mut v.widgets.hovered, p.tint, p.accent, p.text),
        (&mut v.widgets.active, p.tint, p.accent, p.text),
        (&mut v.widgets.open, p.tint, p.accent, p.text),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, line);
        w.fg_stroke = Stroke::new(1.0, text);
        w.corner_radius = radius;
        w.expansion = 0.0;
    }
    v.table.header_fill = p.panel;
    v.table.hovered_row_fill = Some(p.sheet.lerp_to_gamma(p.tint, 0.45));
    v.table.selected_row_fill = Some(p.tint);
    v
}

pub fn install(ctx: &egui::Context) {
    let bold = match fonts() {
        Some((f, bold)) => {
            ctx.set_fonts(f);
            bold
        }
        None => false,
    };
    set_accent(ctx, None);
    ctx.all_styles_mut(|s| {
        let strong = if bold {
            FontFamily::Name("bold".into())
        } else {
            FontFamily::Proportional
        };
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
            (TextStyle::Heading, FontId::new(18.0, strong.clone())),
            (
                TextStyle::Name("strong".into()),
                FontId::new(13.5, strong.clone()),
            ),
            (TextStyle::Name("figure".into()), FontId::new(30.0, strong)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(9.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        // Menus and lists may be this high before they get a scroll bar.
        s.spacing.default_area_size.y = 700.0;
        s.spacing.window_margin = Margin::same(12);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 7.0,
            // "Floating" makes the strength adjustable; the bars still have their own space.
            floating: true,
            floating_width: 7.0,
            floating_allocated_width: 9.0,
            // The other colours would be white on white.
            foreground_color: true,
            dormant_handle_opacity: 0.35,
            active_handle_opacity: 0.45,
            interact_handle_opacity: 0.7,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            ..egui::style::ScrollStyle::solid()
        };
    });
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).text_style(TextStyle::Name("strong".into()))
}

pub fn muted(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(palette(ui).muted)
}

/// The one button in a group that does the main thing.
pub fn primary(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    let p = palette(ui);
    let fill = if enabled { p.accent } else { p.line };
    let color = if enabled { p.on_accent } else { p.muted };
    ui.add_enabled(
        enabled,
        egui::Button::new(strong(text).color(color))
            .fill(fill)
            .stroke(Stroke::NONE),
    )
}

/// A magnifying glass, in front of the text in a search field.
pub fn search_sign() -> egui::Atom<'static> {
    egui::Atom::paint(vec2(16.0, 16.0), |ui, args| {
        let stroke = Stroke::new(1.6, palette(ui).muted);
        let c = args.rect.center();
        ui.painter().circle_stroke(c - vec2(1.5, 1.5), 4.6, stroke);
        ui.painter()
            .line_segment([c + vec2(2.0, 2.0), c + vec2(6.0, 6.0)], stroke);
    })
}

/// The button for something that can't be undone.
pub fn danger(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    let text = strong(text).color(p.on_accent);
    ui.add(egui::Button::new(text).fill(p.bad).stroke(Stroke::NONE))
}

/// Makes the buttons that follow in `ui` larger.
pub fn large_buttons(ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = 36.0;
    ui.spacing_mut().button_padding = egui::vec2(16.0, 6.0);
}

/// A dialog in front of everything else.
pub fn modal(ctx: &egui::Context, name: &'static str) -> egui::Modal {
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(16));
    egui::Modal::new(egui::Id::unique(name)).frame(frame)
}

/// A small "i" in a circle that explains something while the pointer rests on it.
pub fn info(ui: &mut Ui, about: &str, explain: impl FnOnce(&mut Ui)) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, about));
    let p = palette(ui);
    let color = if response.hovered() {
        p.accent
    } else {
        p.muted
    };
    let (c, paint) = (rect.center(), ui.painter());
    paint.circle_stroke(c, 8.5, Stroke::new(1.4, color));
    paint.circle_filled(c - vec2(0.0, 3.8), 1.2, color);
    paint.line_segment(
        [c - vec2(0.0, 1.0), c + vec2(0.0, 4.4)],
        Stroke::new(1.8, color),
    );
    // At once, without the usual wait for a tooltip.
    if response.hovered() {
        response.show_tooltip_ui(explain);
    }
    response
}

/// A small filled circle in a text line.
pub fn dot(ui: &mut Ui, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    response
}

/// Text that stays on one line and is cut off where the space ends.
pub fn line(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.add(egui::Label::new(text).truncate().selectable(false))
}

/// A message in the middle of an otherwise empty area.
pub fn empty(ui: &mut Ui, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.35).max(8.0));
        ui.label(strong(title).size(16.0));
        if !hint.is_empty() {
            let text = muted(ui, hint);
            ui.label(text);
        }
    });
}

/// The program's mark, a spider, and its icon, the spider on a blue ground: the owner's drawings.
const SPIDER_PNG: &[u8] = include_bytes!("../assets/spider.png");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// One of the program's own pictures as straight RGBA, made smaller to at most `most` pixels
/// high by averaging, with the colours weighed by how opaque they are.
fn picture(bytes: &[u8], most: u32) -> Option<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    let (w, h) = (info.width as usize, info.height as usize);
    let k = h.div_ceil(most as usize).max(1);
    let (nw, nh) = (w / k, h / k);
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u64; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let i = ((y * k + dy) * w + x * k + dx) * 4;
                    let alpha = buf[i + 3] as u64;
                    for c in 0..3 {
                        sum[c] += buf[i + c] as u64 * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            for c in 0..3 {
                out.push(sum[c].checked_div(sum[3]).unwrap_or(0) as u8);
            }
            out.push((sum[3] / (k * k) as u64) as u8);
        }
    }
    Some((out, nw as u32, nh as u32))
}

/// The program's icon for the window and the task bar.
pub fn icon() -> egui::IconData {
    let (rgba, width, height) = picture(ICON_PNG, 256).unwrap_or_default();
    egui::IconData {
        rgba,
        width,
        height,
    }
}

/// The spider, `height` points high, in a colour.
pub fn mark(ui: &mut Ui, height: f32, color: Color32) -> Response {
    let id = egui::Id::unique("spidercraft-mark");
    let texture = ui.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id));
    let texture = texture.unwrap_or_else(|| {
        let texture = picture(SPIDER_PNG, 256).map(|(rgba, w, h)| {
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            ui.ctx()
                .load_texture("spidercraft-mark", image, egui::TextureOptions::LINEAR)
        });
        ui.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    match texture {
        Some(t) => {
            let size = t.resolution_vec2();
            let width = height * size.x / size.y;
            // The drawing is near white, so the colour shows as it is.
            ui.add(egui::Image::new((t.id(), vec2(width, height))).tint(color))
        }
        None => {
            ui.allocate_exact_size(vec2(height, height), Sense::hover())
                .1
        }
    }
}

/// A list with ticks: for choosing which views or tabs are listed.
pub fn list_sign() -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(16.0, 16.0), |ui, args| {
        let (c, color) = (args.rect.center(), args.fallback_text_color);
        let stroke = egui::Stroke::new(1.5, color);
        let painter = ui.painter();
        for y in [-4.5, 0.0, 4.5] {
            let at = |x: f32, dy: f32| c + egui::vec2(x, y + dy);
            let tick = vec![at(-6.5, 0.0), at(-5.0, 1.5), at(-2.5, -1.5)];
            painter.add(egui::Shape::line(tick, stroke));
            painter.line_segment([at(0.5, 0.0), at(7.0, 0.0)], stroke);
        }
    })
}

/// An arrow down into a tray: saving a file.
pub fn save_sign(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(17.0, 17.0), move |ui, args| {
        let c = args.rect.center();
        let stroke = egui::Stroke::new(1.8, color);
        let painter = ui.painter();
        let at = |x: f32, y: f32| c + egui::vec2(x, y) * 0.85;
        painter.line_segment([at(0.0, -8.0), at(0.0, 3.0)], stroke);
        painter.add(egui::Shape::line(
            vec![at(-4.5, -1.5), at(0.0, 3.0), at(4.5, -1.5)],
            stroke,
        ));
        painter.add(egui::Shape::line(
            vec![at(-8.0, 2.0), at(-8.0, 8.0), at(8.0, 8.0), at(8.0, 2.0)],
            stroke,
        ));
    })
}

/// The text of a button that begins a bit in, to leave room for a sign.
pub fn indented(ui: &Ui, text: &str, color: Option<Color32>, by: f32) -> egui::WidgetText {
    let format = egui::TextFormat {
        font_id: egui::TextStyle::Button.resolve(ui.style()),
        // The button fills in its own colour.
        color: color.unwrap_or(Color32::PLACEHOLDER),
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(text, by, format);
    job.into()
}

/// The whole name at once on hover, when a button with `text` and `right` beside it had to cut it short.
pub fn whole_on_hover(
    ui: &Ui,
    response: egui::Response,
    text: &str,
    right: &str,
) -> egui::Response {
    let width = |t: &str| {
        egui::WidgetText::from(t)
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            )
            .size()
            .x
    };
    let spacing = &ui.spacing();
    let needed =
        width(text) + width(right) + 2.0 * spacing.button_padding.x + spacing.item_spacing.x;
    // At once, without the usual wait, as the name can't be read otherwise.
    if needed > response.rect.width() + 0.5 && response.hovered() {
        response.show_tooltip_text(text);
    }
    response
}

/// The user's own folder, as the system names it, and how it is written instead when shown.
fn home() -> Option<(String, &'static str)> {
    let (var, instead) = if cfg!(windows) {
        ("USERPROFILE", "%USERPROFILE%")
    } else {
        ("HOME", "~")
    };
    let home = std::env::var(var).ok()?;
    let home = home.trim_end_matches(['\\', '/']).to_string();
    (home.len() > 3).then_some((home, instead))
}

/// A text with paths, shown without the user's own folder, so that a name or a picture of the
/// screen doesn't give it away. Also finds the folder written with doubled backslashes, as in JSON.
pub fn without_home(text: &str) -> String {
    match home() {
        Some((home, instead)) => replace_home(text, &home, instead),
        None => text.to_string(),
    }
}

fn replace_home(text: &str, home: &str, instead: &str) -> String {
    let mut out = text.to_string();
    for form in [home.replace('\\', "\\\\"), home.to_string()] {
        // Windows doesn't care about capital letters in paths.
        loop {
            let lower = out.to_lowercase();
            let Some(at) = lower.find(&form.to_lowercase()) else {
                break;
            };
            // Only when the lowercase text is as long as the text, so the place is right.
            if lower.len() != out.len() {
                out = out.replace(&form, instead);
                break;
            }
            out.replace_range(at..at + form.len(), instead);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_users_folder_is_not_shown() {
        let home = r"C:\Users\someone";
        let json = r#""command": "C:\\Users\\someone\\app\\SpiderCraft.exe""#;
        assert_eq!(
            super::replace_home(json, home, "%USERPROFILE%"),
            r#""command": "%USERPROFILE%\\app\\SpiderCraft.exe""#
        );
        let line = r#"claude mcp add spidercraft -- "c:\users\Someone\app\SpiderCraft.exe" mcp"#;
        assert_eq!(
            super::replace_home(line, home, "%USERPROFILE%"),
            r#"claude mcp add spidercraft -- "%USERPROFILE%\app\SpiderCraft.exe" mcp"#
        );
        assert_eq!(super::replace_home("D:\\data", home, "~"), "D:\\data");
    }

    use super::*;

    /// Contrast between two colours, from 1 to 21, as WCAG 2 defines it.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_accent_can_be_read() {
        for dark in [false, true] {
            for hue in std::iter::once(None).chain((0..360).map(Some)) {
                let p = with_accent(dark, hue);
                for (what, a, b) in [
                    ("the text on the main button", p.on_accent, p.accent),
                    ("the accent on the window", p.accent, p.panel),
                    ("the accent on a list", p.accent, p.sheet),
                    ("the text on what is selected", p.text, p.tint),
                    ("the less important text there", p.muted, p.tint),
                ] {
                    let c = contrast(a, b);
                    assert!(c >= 4.5, "{what}: {c:.2} (dark {dark}, hue {hue:?})");
                }
            }
        }
    }

    #[test]
    fn the_standard_hue_is_that_of_the_standard_colour() {
        let close = |a: Color32, b: Color32| {
            a.to_array()
                .iter()
                .zip(b.to_array())
                .all(|(a, b)| a.abs_diff(b) < 40)
        };
        for dark in [false, true] {
            let own = with_accent(dark, Some(STANDARD_HUE));
            assert!(close(own.accent, with_accent(dark, None).accent));
        }
    }
}
