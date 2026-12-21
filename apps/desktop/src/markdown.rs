//! Chat content stays selectable and uses the same text stack as the editor.
use crate::{state::Studio, theme::Theme};
use canvas_core::markdown::{self, Block, Run};
use rune::{El, Link, Span, TextStyle, col, el, row};

struct Chat {
    t: Theme,
    size: f32,
    line: f32,
}

pub fn message(content: &str, t: Theme, compact: bool) -> El {
    let chat = Chat {
        t,
        size: if compact { 13. } else { 14. },
        line: if compact { 18. } else { 21. },
    };
    let mut view = col().w_full().gap(if compact { 6. } else { 8. });
    for b in markdown::parse(content) {
        view = view.child(chat.block(&b));
    }
    view
}
impl Chat {
    fn rich(&self, runs: &[Run], size: f32, weight: f32, code: bool) -> El {
        let t = self.t;
        let mut s = String::new();
        let mut spans = vec![];
        let mut strikes = vec![];
        let mut links = vec![];
        for run in runs {
            let start = s.len();
            s.push_str(&run.text);
            let end = s.len();
            let mut span = Span::new(start, end);
            if run.strong {
                span = span.weight(670.);
            }
            if run.italic {
                span = span.italic();
            }
            if code || run.code {
                span = span.mono().size(size - 1.);
            }
            if run.code {
                span = span.bg(t.field, 2.);
            }
            if run.strike {
                strikes.push((start, end));
            }
            if let Some(url) = &run.url {
                span = span.color(t.accent).underline(t.accent);
                links.push(Link::new(start..end, url).help(url));
            }
            spans.push(span);
        }
        let line = self.line + size - self.size;
        let mut view = rune::rich(s, spans)
            .font(TextStyle::new(size, weight).lh(line))
            .color(t.text)
            .wrap()
            .selectable(true);
        for (a, b) in strikes {
            view = view.strike(a, b, Some(t.dim));
        }
        if !links.is_empty() {
            for link in links {
                view = view.link(link);
            }
            view = view.on_link(|_: &mut Studio, url, tx| {
                let _ = tx.open_url(url);
            });
        }
        view
    }
    fn block(&self, b: &Block) -> El {
        let t = self.t;
        let mut content = if b.divider {
            t.rule()
        } else if !b.table.is_empty() {
            let mut table = col().w_full().gap(1.).fill(t.line).clip_corners([8.; 4]);
            for (index, cells) in b.table.iter().enumerate() {
                let mut tr = row().w_full().gap(1.);
                for cell in cells {
                    let view = self.rich(
                        cell,
                        self.size - 1.,
                        if index == 0 { 620. } else { 400. },
                        false,
                    );
                    tr = tr.child(
                        el().w(0.)
                            .grow(1.)
                            .min_w(0.)
                            .px(9.)
                            .py(6.)
                            .fill(if index == 0 { t.field } else { t.panel })
                            .child(view.w_full()),
                    );
                }
                table = table.child(tr);
            }
            col()
                .w_full()
                .padding(1.)
                .fill(t.line)
                .radius(9.)
                .child(table)
        } else if let Some(language) = &b.code {
            let mut code = col()
                .w_full()
                .px(12.)
                .py(10.)
                .gap(6.)
                .radius(10.)
                .fill(t.field);
            if !language.is_empty() {
                code = code.child(t.caption(language));
            }
            code.child(self.rich(&b.runs, self.size, 400., true).w_full())
        } else {
            let size = self.size
                + match b.heading {
                    0 => 0.,
                    1 => 6.,
                    2 => 4.,
                    _ => 1.5,
                };
            self.rich(
                &b.runs,
                size,
                if b.heading > 0 { 660. } else { 400. },
                false,
            )
            .w_full()
        };
        if b.indent > 0 {
            let mut item = row().w_full().pl((b.indent - 1) as f32 * 15.).gap(6.);
            let marker = b.marker.as_deref().unwrap_or("");
            item = item.child(
                crate::theme::label(marker, self.size, 500., t.dim)
                    .min_w(14.)
                    .h(self.line)
                    .center_y(),
            );
            content = item.child(el().grow(1.).min_w(0.).child(content));
        }
        if b.quote {
            content = row()
                .w_full()
                .gap(10.)
                .child(el().w(3.).radius(1.5).fill(t.down))
                .child(el().grow(1.).min_w(0.).child(content));
        }
        content
    }
}
