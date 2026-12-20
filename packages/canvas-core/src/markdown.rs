//! Portable chat formatting. All clients receive plain text runs with native
//! styling. Never interpret HTML or fetch remote images from a conversation.
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;

#[derive(Default, Serialize, Debug)]
pub struct Run {
    pub text: String,
    pub strong: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub url: Option<String>,
}

#[derive(Default, Serialize, Debug)]
pub struct Block {
    pub runs: Vec<Run>,
    pub heading: u8,
    pub quote: bool,
    pub indent: usize,
    pub marker: Option<String>,
    pub code: Option<String>,
    pub divider: bool,
    pub table: Vec<Vec<Vec<Run>>>,
}

#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    current: Block,
    lists: Vec<Option<u64>>,
    quotes: usize,
    strong: usize,
    italic: usize,
    strike: usize,
    url: Option<String>,
}

impl Reader {
    fn flush(&mut self) {
        let b = &mut self.current;
        if b.runs.is_empty() && b.table.is_empty() && !b.divider {
            return;
        }
        if b.code.is_some()
            && let Some(r) = b.runs.last_mut()
            && r.text.ends_with('\n')
        {
            r.text.pop();
        }
        b.indent = self.lists.len().min(6);
        b.quote = self.quotes > 0;
        self.blocks.push(std::mem::take(b));
    }
    fn push(&mut self, text: &str, code: bool) {
        let strong = self.strong > 0;
        let italic = self.italic > 0;
        let strike = self.strike > 0;
        let runs = &mut self.current.runs;
        if let Some(prev) = runs.last_mut()
            && prev.strong == strong
            && prev.italic == italic
            && prev.strike == strike
            && prev.code == code
            && prev.url == self.url
        {
            prev.text.push_str(text);
        } else {
            runs.push(Run {
                text: text.into(),
                strong,
                italic,
                strike,
                code,
                url: self.url.clone(),
            });
        }
    }
    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Heading { level, .. } => {
                self.flush();
                self.current.heading = level as u8;
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes += 1;
            }
            Tag::CodeBlock(info) => {
                self.flush();
                self.current.code = Some(match info {
                    CodeBlockKind::Indented => String::new(),
                    CodeBlockKind::Fenced(v) => v
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .chars()
                        .take(40)
                        .collect(),
                });
            }
            Tag::List(start) => {
                self.flush();
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                self.current.marker = Some(if let Some(Some(n)) = self.lists.last_mut() {
                    let marker = format!("{n}.");
                    *n = n.saturating_add(1);
                    marker
                } else {
                    "•".into()
                });
            }
            Tag::Strong => self.strong += 1,
            Tag::Emphasis => self.italic += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => {
                let url = dest_url.as_ref();
                self.url = (url.len() <= 2048
                    && (url.starts_with("https://") || url.starts_with("http://"))
                    && !url.chars().any(|c| c.is_whitespace() || c.is_control()))
                .then(|| url.to_owned());
            }
            Tag::Table(_) => self.flush(),
            Tag::TableHead | Tag::TableRow => self.current.table.push(Vec::new()),
            _ => {}
        }
    }
    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Strong => self.strong -= 1,
            TagEnd::Emphasis => self.italic -= 1,
            TagEnd::Strikethrough => self.strike -= 1,
            TagEnd::Link => self.url = None,
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes -= 1;
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::TableCell => {
                if let Some(row) = self.current.table.last_mut() {
                    row.push(std::mem::take(&mut self.current.runs));
                }
            }
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::CodeBlock
            | TagEnd::Item
            | TagEnd::HtmlBlock
            | TagEnd::Table => self.flush(),
            _ => {}
        }
    }
}

pub fn parse(text: &str) -> Vec<Block> {
    let plain = || {
        vec![Block {
            runs: vec![Run {
                text: text.into(),
                ..Run::default()
            }],
            ..Block::default()
        }]
    };
    if text.len() > 128_000 {
        return plain();
    }
    let mut reader = Reader::default();
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for (count, event) in Parser::new_ext(text, options).enumerate() {
        if count > 16_384 || reader.blocks.len() > 512 {
            return plain();
        }
        match event {
            Event::Start(tag) => reader.start(tag),
            Event::End(tag) => reader.end(tag),
            Event::Code(t) => reader.push(&t, true),
            Event::Text(t) | Event::InlineHtml(t) | Event::Html(t) => reader.push(&t, false),
            Event::SoftBreak | Event::HardBreak => reader.push("\n", false),
            Event::TaskListMarker(done) => {
                reader.current.marker = Some(if done { "☑" } else { "☐" }.into())
            }
            Event::Rule => {
                reader.flush();
                reader.current.divider = true;
                reader.flush();
            }
            _ => {}
        }
    }
    reader.flush();
    if reader.blocks.is_empty() {
        plain()
    } else {
        reader.blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_chat_and_nested_lists() {
        let b = parse(
            "## Forma ®\n\nUse **16 *px*** of `space`.\n\n3. First\n   - [x] Done\n4. Last\n\n> ~~Before~~\n\n---\n\n```css\np { color: red; }\n```",
        );
        assert_eq!(b[0].heading, 2);
        assert!(b[1].runs[2].strong && b[1].runs[2].italic);
        assert!(b[1].runs[4].code);
        assert_eq!(b[2].marker.as_deref(), Some("3."));
        assert_eq!(b[3].indent, 2);
        assert_eq!(b[3].marker.as_deref(), Some("☑"));
        assert_eq!(b[4].marker.as_deref(), Some("4."));
        assert!(b[5].quote && b[5].runs[0].strike);
        assert!(b[6].divider);
        assert_eq!(b[7].code.as_deref(), Some("css"));
        assert_eq!(b[7].runs[0].text, "p { color: red; }");
    }

    #[test]
    fn streaming_and_untrusted_chat() {
        let text = "**A** [site](https://example.com) ![sample](https://example.com/pixel.png) [bad](file:///abc) <script>x</script> \n\n| Name | Size |\n| --- | --- |\n| **Header** | 40 |";
        for (i, _) in text.char_indices() {
            let _ = parse(&text[..i]);
        }
        let b = parse(text);
        let urls: Vec<_> = b[0].runs.iter().filter_map(|r| r.url.as_deref()).collect();
        assert_eq!(urls, vec!["https://example.com"]);
        assert_eq!(b[1].table.len(), 2);
        assert!(b[1].table[1][0][0].strong);
    }
}
