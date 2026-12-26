//! What the user sees between the tap on the icon and the first screen:
//! `[splash]` in `uxide.toml`, for every platform.

use std::path::Path;

use image::DynamicImage;

use crate::icons;
use crate::project::Project;
use crate::util::{remove, remove_folder, write_if_changed};

/// How round the corners of the app's icon are, as a part of its width.
const ROUND: f32 = 0.22;

/// The picture and the colors, with what they are when nobody has said it.
pub struct Splash {
    picture: DynamicImage,
    dark_picture: Option<DynamicImage>,
    /// The icon has corners, as on the home screen; a picture is left alone.
    is_icon: bool,
    /// The longer side, in points.
    pub size: u32,
    pub background: String,
    pub dark_background: String,
}

pub fn load(project: &Project) -> Result<Splash, String> {
    let config = &project.config.splash;
    let open = |path: &Path| {
        let path = project.dir.join(path);
        image::open(&path)
            .map_err(|error| format!("uxide.toml: could not read the splash image {}: {error}", path.display()))
    };
    let picture = config.image.as_deref().map(open).transpose()?;
    let is_icon = picture.is_none();
    // That one may be written in any way a browser knows, and white says nothing.
    let theme = project.config.web.theme_color.clone().filter(|color| is_color(color) && color != "#ffffff");
    let light = config.background.clone().or(theme);
    let background = light.clone().unwrap_or_else(|| "#ffffff".to_string());
    // One color of the app's own is meant for both, and nothing said is what the system does.
    let dark_background = config.dark_background.clone().or(light).unwrap_or_else(|| "#000000".to_string());
    Ok(Splash {
        picture: match picture {
            Some(picture) => picture,
            None => icons::load(project)?,
        },
        dark_picture: config.dark_image.as_deref().map(open).transpose()?,
        is_icon,
        size: config.size,
        background,
        dark_background,
    })
}

impl Splash {
    /// Writes the picture for a screen with `scale` pixels in a point, in the
    /// middle of a transparent square if `canvas` points are given.
    fn write(&self, dark: bool, scale: u32, canvas: Option<u32>, path: &Path) -> Result<(), String> {
        let picture = if dark { self.dark_picture.as_ref() } else { None }.unwrap_or(&self.picture);
        let round = if self.is_icon && !(dark && self.dark_picture.is_some()) { ROUND } else { 0.0 };
        icons::write_fitted(picture, self.size * scale, round, canvas.map(|canvas| canvas * scale), path)
    }

    /// The parts of the asset catalog that `UILaunchScreen` names.
    pub fn write_ios(&self, catalog: &Path) -> Result<(), String> {
        let info = r#""info" : { "author" : "xcode", "version" : 1 }"#;
        let dark = r#""appearances" : [ { "appearance" : "luminosity", "value" : "dark" } ]"#;
        let color = |color: &str| {
            let part = |at: usize| format!("0x{}", color[at..at + 2].to_uppercase());
            format!(
                r#""color" : {{ "color-space" : "srgb", "components" : {{ "alpha" : "1.000", "red" : "{}", "green" : "{}", "blue" : "{}" }} }}, "idiom" : "universal""#,
                part(1),
                part(3),
                part(5)
            )
        };
        let colors = format!(
            "{{ \"colors\" : [ {{ {} }}, {{ {dark}, {} }} ], {info} }}\n",
            color(&self.background),
            color(&self.dark_background)
        );
        write_if_changed(&catalog.join("SplashBackground.colorset/Contents.json"), colors.as_bytes())?;

        let folder = catalog.join("Splash.imageset");
        let mut images = Vec::new();
        for scale in 1..=3 {
            for is_dark in [false, true] {
                let name = format!("splash{}@{scale}x.png", if is_dark { "-dark" } else { "" });
                if is_dark && self.dark_picture.is_none() {
                    remove(&folder.join(name))?;
                    continue;
                }
                self.write(is_dark, scale, None, &folder.join(&name))?;
                let look = if is_dark { format!("{dark}, ") } else { String::new() };
                images
                    .push(format!(r#"{{ {look}"filename" : "{name}", "idiom" : "universal", "scale" : "{scale}x" }}"#));
            }
        }
        let contents = format!("{{ \"images\" : [ {} ], {info} }}\n", images.join(", "));
        write_if_changed(&folder.join("Contents.json"), contents.as_bytes())
    }

    /// The picture and the colors as resources. Android 12 and later show an
    /// icon of 288 points, of which a circle of 192 is seen; older versions show
    /// the same through the background of the window.
    pub fn write_android(&self, resources: &Path) -> Result<(), String> {
        for (is_dark, night, color) in [(false, "", &self.background), (true, "-night", &self.dark_background)] {
            let colors = format!("<resources>\n    <color name=\"uxide_splash\">{color}</color>\n</resources>\n");
            write_if_changed(&resources.join(format!("values{night}/splash.xml")), colors.as_bytes())?;
            let folder = resources.join(format!("drawable{night}-xxxhdpi"));
            if is_dark && self.dark_picture.is_none() {
                remove_folder(&folder)?;
            } else {
                self.write(is_dark, 4, Some(288), &folder.join("uxide_splash.png"))?;
            }
        }
        Ok(())
    }

    /// What is in the page until the app is there. `folder` gets the pictures.
    pub fn web(&self, folder: &Path) -> Result<String, String> {
        // Sharp on every screen, and no larger than it has to be.
        self.write(false, 3, None, &folder.join("splash.png"))?;
        let mut picture = format!(
            "<img src=\"icons/splash.png\" alt=\"\" style=\"max-width: {0}px; max-height: {0}px\" />",
            self.size
        );
        if self.dark_picture.is_some() {
            self.write(true, 3, None, &folder.join("splash-dark.png"))?;
            picture = format!(
                "<picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"icons/splash-dark.png\" />{picture}</picture>"
            );
        }
        Ok(format!("{picture}\n      <div class=\"progress\"></div>"))
    }
}

/// Whether a text is a color as every platform reads it: `#rrggbb`.
pub fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|digit| digit.is_ascii_hexdigit())
}
