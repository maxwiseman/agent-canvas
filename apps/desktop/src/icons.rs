//! Shared web artwork, rendered and tinted as native Rune icons.
use rune::Icon;

macro_rules! glyphs {
    ($($name:ident: $body:literal),* $(,)?) => {$(
        pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round">"#,
                $body, "</g>"
            ),
        };
    )*}
}

include!("lucide.rs");

// The hoodie preset has no Lucide equivalent.
glyphs! {
    HOODIE: r#"<path d="M7 6C7 0.5 17 0.5 17 6L21 8L22 19L18 20L17 13V21H7V13L6 20L2 19L3 8ZM7 6L12 9L17 6M10 10V13M14 10V13M9 18L10 16H14L15 18"/>"#,
}
