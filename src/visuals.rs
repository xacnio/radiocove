use std::borrow::Cow;

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;

pub struct Icons;

static ASSETS: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/icons");

impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(path
            .strip_prefix("icons/")
            .and_then(|name| ASSETS.get_file(name))
            .map(|file| Cow::Borrowed(file.contents())))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ASSETS
            .files()
            .filter(|_| path.trim_end_matches('/') == "icons")
            .filter_map(|file| file.path().to_str())
            .map(|name| format!("icons/{name}").into())
            .collect())
    }
}

pub fn icon(name: &str, size: f32, color: Rgba) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

pub fn alpha(color: Rgba, opacity: f32) -> Rgba {
    Rgba {
        a: opacity,
        ..color
    }
}

pub fn blend(base: Rgba, overlay: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: base.r + (overlay.r - base.r) * amount,
        g: base.g + (overlay.g - base.g) * amount,
        b: base.b + (overlay.b - base.b) * amount,
        ..base
    }
}
