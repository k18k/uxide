//! Every icon a platform needs, made from the one image in `uxide.toml`.

use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, Rgba, RgbaImage};

use crate::project::Project;
use crate::template::DEFAULT_ICON;
use crate::util::write_if_changed;

/// The app's icon, or Uxide's default one.
pub fn load(project: &Project) -> Result<DynamicImage, String> {
    let Some(relative) = &project.config.app.icon else {
        return image::load_from_memory(DEFAULT_ICON).map_err(|error| format!("internal error: default icon: {error}"));
    };
    let path = project.dir.join(relative);
    let icon = image::open(&path)
        .map_err(|error| format!("uxide.toml: could not read the icon {}: {error}", path.display()))?;
    if icon.width() != icon.height() {
        return Err(format!(
            "uxide.toml: the icon {} is {}x{}; it must be square",
            path.display(),
            icon.width(),
            icon.height()
        ));
    }
    if icon.width() < 1024 {
        println!(
            "warning: the icon {} is {} pixels wide; use 1024 or more, or it will look soft on large screens",
            path.display(),
            icon.width()
        );
    }
    Ok(icon)
}

fn encode(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|error| format!("could not encode an icon: {error}"))?;
    Ok(bytes.into_inner())
}

/// The icon at `size` pixels, as a PNG file.
pub fn picture(icon: &DynamicImage, size: u32) -> Result<Vec<u8>, String> {
    encode(&icon.resize_exact(size, size, FilterType::Lanczos3).to_rgba8())
}

/// Writes the icon at `size` pixels.
pub fn write(icon: &DynamicImage, size: u32, path: &Path) -> Result<(), String> {
    write_if_changed(path, &picture(icon, size)?)
}

/// Writes the icon at `size` pixels with no transparency, as the App Store requires.
pub fn write_opaque(icon: &DynamicImage, size: u32, path: &Path) -> Result<(), String> {
    let mut resized = icon.resize_exact(size, size, FilterType::Lanczos3).to_rgba8();
    for pixel in resized.pixels_mut() {
        let alpha = f32::from(pixel[3]) / 255.0;
        for channel in 0..3 {
            // Blend onto white.
            pixel[channel] = (f32::from(pixel[channel]) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        }
        pixel[3] = 255;
    }
    write_if_changed(path, &encode(&resized)?)
}

/// Writes the icon shrunk onto a transparent canvas of `size` pixels, taking
/// `portion` of it: the shape Android's adaptive icons expect, which crop the edges.
pub fn write_padded(icon: &DynamicImage, size: u32, portion: f32, path: &Path) -> Result<(), String> {
    let inner = (size as f32 * portion).round() as u32;
    let resized = icon.resize_exact(inner, inner, FilterType::Lanczos3).to_rgba8();
    let mut canvas = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    let offset = i64::from((size - inner) / 2);
    image::imageops::overlay(&mut canvas, &resized, offset, offset);
    write_if_changed(path, &encode(&canvas)?)
}

/// Writes a picture so that its longer side has `size` pixels, with corners as
/// round as `round` says, a part of that. With `canvas` it is in the middle of a
/// transparent square of so many pixels.
pub fn write_fitted(
    picture: &DynamicImage,
    size: u32,
    round: f32,
    canvas: Option<u32>,
    path: &Path,
) -> Result<(), String> {
    let mut fitted = picture.resize(size, size, FilterType::Lanczos3).to_rgba8();
    let (width, height, radius) = (fitted.width() as f32, fitted.height() as f32, size as f32 * round);
    if radius > 0.0 {
        for (x, y, pixel) in fitted.enumerate_pixels_mut() {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            // How far the pixel is from where the corner begins to turn.
            let (dx, dy) =
                ((radius - x).max(x - width + radius).max(0.0), (radius - y).max(y - height + radius).max(0.0));
            let inside = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            pixel[3] = (f32::from(pixel[3]) * inside).round() as u8;
        }
    }
    if let Some(canvas) = canvas {
        let mut square = RgbaImage::from_pixel(canvas, canvas, Rgba([0, 0, 0, 0]));
        let offset = |side: u32| (i64::from(canvas) - i64::from(side)) / 2;
        image::imageops::overlay(&mut square, &fitted, offset(fitted.width()), offset(fitted.height()));
        fitted = square;
    }
    write_if_changed(path, &encode(&fitted)?)
}

/// The color of the icon's top-left corner as `#rrggbb`, used as the
/// background behind an adaptive icon.
pub fn corner_color(icon: &DynamicImage) -> String {
    let pixel = icon.to_rgba8().get_pixel(icon.width() / 16, icon.height() / 16).0;
    format!("#{:02x}{:02x}{:02x}", pixel[0], pixel[1], pixel[2])
}
