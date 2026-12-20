//! Puts the program's icon, the spider on a blue ground, into `spidercraft.exe` on Windows, so the
//! file, a link to it on the desktop and the start menu show it. No tool outside Rust is needed:
//! the icon is made from `assets/icon.png` and written as a Windows resource file, which the linker
//! takes as it is.

use std::io::Write;
use std::path::PathBuf;

/// The sizes Windows asks for, largest first.
const SIZES: [u32; 6] = [256, 64, 48, 32, 24, 16];

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-changed=build.rs");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if !windows || !msvc {
        return;
    }
    let bytes = std::fs::read("assets/icon.png").expect("assets/icon.png");
    let (rgba, w, h) = decode(&bytes);
    let images: Vec<Vec<u8>> = SIZES
        .iter()
        .map(|&n| encode(&shrink(&rgba, w, h, n), n))
        .collect();
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("icon.res");
    std::fs::write(&out, resources(&images)).expect("icon.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// The picture as straight RGBA, with its width and height.
fn decode(bytes: &[u8]) -> (Vec<u8>, u32, u32) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("a png");
    let mut buf = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut buf).expect("a picture");
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => panic!("assets/icon.png is {other:?}, not RGB or RGBA"),
    };
    (rgba, info.width, info.height)
}

/// The picture made `n` pixels square by averaging each part of it, the colours weighed by how
/// opaque they are.
fn shrink(rgba: &[u8], w: u32, h: u32, n: u32) -> Vec<u8> {
    let (w, h, n) = (w as usize, h as usize, n as usize);
    let mut out = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        let (top, bottom) = (y * h / n, ((y + 1) * h / n).max(y * h / n + 1));
        for x in 0..n {
            let (left, right) = (x * w / n, ((x + 1) * w / n).max(x * w / n + 1));
            let mut sum = [0u64; 4];
            for sy in top..bottom {
                for sx in left..right {
                    let i = (sy * w + sx) * 4;
                    let alpha = rgba[i + 3] as u64;
                    for c in 0..3 {
                        sum[c] += rgba[i + c] as u64 * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = ((bottom - top) * (right - left)) as u64;
            for c in 0..3 {
                out.push(sum[c].checked_div(sum[3]).unwrap_or(0) as u8);
            }
            out.push((sum[3] / count) as u8);
        }
    }
    out
}

fn encode(rgba: &[u8], n: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, n, n);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a png header");
    writer.write_image_data(rgba).expect("a png");
    writer.finish().expect("a png");
    bytes
}

/// A resource file with one icon in several sizes: an empty first entry, as the format wants, then
/// each picture, then the list of them.
fn resources(images: &[Vec<u8>]) -> Vec<u8> {
    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    let mut res = Vec::new();
    entry(&mut res, 0, 0, &[], 0);
    for (i, image) in images.iter().enumerate() {
        entry(&mut res, RT_ICON, i as u16 + 1, image, 0x1010);
    }
    let mut group = Vec::new();
    for v in [0u16, 1, images.len() as u16] {
        group.extend(v.to_le_bytes());
    }
    for (i, (image, &n)) in images.iter().zip(SIZES.iter()).enumerate() {
        // 256 is written as 0.
        let side = if n >= 256 { 0 } else { n as u8 };
        group.extend([side, side, 0, 0]);
        group.extend(1u16.to_le_bytes());
        group.extend(32u16.to_le_bytes());
        group.extend((image.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
    }
    entry(&mut res, RT_GROUP_ICON, 1, &group, 0x1030);
    res
}

/// One resource: a header with its kind and number, then its data, padded to four bytes.
fn entry(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8], flags: u16) {
    let mut w = |b: &[u8]| res.write_all(b).expect("memory");
    w(&(data.len() as u32).to_le_bytes());
    w(&32u32.to_le_bytes());
    w(&[0xff, 0xff]);
    w(&kind.to_le_bytes());
    w(&[0xff, 0xff]);
    w(&name.to_le_bytes());
    w(&0u32.to_le_bytes()); // data version
    w(&flags.to_le_bytes());
    // English (United States), as resources without words usually are.
    w(&(if kind == 0 { 0u16 } else { 0x0409 }).to_le_bytes());
    w(&0u32.to_le_bytes()); // version
    w(&0u32.to_le_bytes()); // characteristics
    w(data);
    let pad = (4 - data.len() % 4) % 4;
    w(&[0u8; 3][..pad]);
}
