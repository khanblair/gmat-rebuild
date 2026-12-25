//! The prototype's own icons, drawn from the SVG files in `assets/icons/proto`.

use gpui_kit::{Styled, component::Icon, px};

macro_rules! glyphs {
    ($($variant:ident => $file:literal,)*) => {
        /// One icon of the interface.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Glyph {
            $($variant,)*
        }

        impl Glyph {
            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$variant => {
                        include_bytes!(concat!("../../../assets/icons/proto/", $file, ".svg"))
                    })*
                }
            }
        }
    };
}

glyphs! {
    ArrowUp => "arrow_up",
    Bolt => "bolt",
    Calc => "calc",
    Chart => "chart",
    Check => "check",
    ChevronDown => "chevron_down",
    ChevronRight => "chevron_right",
    ChevronUp => "chevron_up",
    Close => "close",
    End => "end",
    Err => "err",
    Eye => "eye",
    File => "file",
    Flag => "flag",
    Flame => "flame",
    Hw => "hw",
    Info => "info",
    List => "list",
    Map => "map",
    Monitor => "monitor",
    Moon => "moon",
    Ok => "ok",
    Orbit => "orbit",
    PanelLeft => "panel_left",
    PanelRight => "panel_right",
    Pause => "pause",
    PauseFill => "pause_fill",
    Pencil => "pencil",
    Play => "play",
    PlayFill => "play_fill",
    Plot => "plot",
    Prop => "prop",
    Record => "record",
    Ring => "ring",
    Sat => "sat",
    Search => "search",
    Settings => "settings",
    Shield => "shield",
    Slash => "slash",
    Spin => "spin",
    Stop => "stop",
    StopFill => "stop_fill",
    Sun => "sun",
    Target => "target",
    Vary => "vary",
    Warn => "warn",
}

impl Glyph {
    /// The icon at `size` logical pixels. It takes the text color unless one is set.
    pub fn icon(self, size: f32) -> Icon {
        Icon::empty().data(self.bytes()).size(px(size))
    }
}
