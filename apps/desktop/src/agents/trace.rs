use super::*;
use canvas_core::{ToolActivity, ToolStatus};

fn symbol(tool: &str) -> &'static rune::Icon {
    match tool {
        "inspect_canvas" => &i::SEARCH,
        "inspect_vector" | "edit_vector" => &i::VECTOR,
        "edit_layers" => &i::LAYERS,
        "preview_artwork" => &i::IMAGE,
        "design_product" => &i::FRAME,
        "write_guide" => &i::BOOK,
        "switch_logo" => &i::COMPONENT,
        "change_avatar" => &i::CIRCLE,
        "train_style" => &i::TRAINER,
        _ => &i::CHECKLIST,
    }
}

impl Messages {
    pub fn trace(self, s: &Studio, id: Id, index: usize, note: &Note) -> Option<El> {
        let all: Vec<&ToolActivity> = note.trace.iter().chain(s.cloud.trace(id, index)).collect();
        if all.is_empty() {
            return None;
        }
        let t = self.t;
        let mut list = col().w_full().gap(1.);
        let key = (id, index, usize::MAX);
        let expanded = s.trace_expansion.get(&key).copied().unwrap_or(false);
        let threshold = if self.compact { 3 } else { 4 };
        let keep = if self.compact { 1 } else { 2 };
        let count = all.len();
        let fold = count > threshold;
        if fold {
            let title = if expanded {
                "Show fewer calls".to_owned()
            } else {
                format!("{} earlier tool calls", count - keep)
            };
            list = list.child(
                row()
                    .key(format!("trace-{id}-{index}-more"))
                    .label(&title)
                    .role("button")
                    .focusable(true)
                    .gap(8.)
                    .px(4.)
                    .h(27.)
                    .radius(7.)
                    .center_y()
                    .hover(t.hover)
                    .child(icon(&i::ELLIPSIS, 15.).color(t.dim))
                    .child(t.caption(title))
                    .child(icon(if expanded { &i::DOWN } else { &i::RIGHT }, 11.).color(t.faint))
                    .on_press(move |s: &mut Studio| {
                        s.trace_expansion.insert(key, !expanded);
                    }),
            );
        }
        for (i, item) in
            all.into_iter()
                .enumerate()
                .skip(if fold && !expanded { count - keep } else { 0 })
        {
            let key = (id, index, i);
            let open = s.trace_expansion.get(&key).copied().unwrap_or(false);
            let color = match item.status {
                ToolStatus::Running => t.accent,
                ToolStatus::Complete => t.dim,
                ToolStatus::Failed => t.danger,
            };
            let mut line = row()
                .key(format!("trace-{id}-{index}-{i}"))
                .label(format!("{} · {}", item.title, item.tool))
                .role("button")
                .focusable(true)
                .focus_ring(2., 0., t.accent)
                .center_y()
                .h(if self.compact { 26. } else { 29. })
                .gap(8.)
                .px(4.)
                .radius(7.)
                .hover(t.hover)
                .child(icon(symbol(&item.tool), 15.).color(color))
                .child(
                    label(
                        &item.title,
                        if self.compact { 12. } else { 13. },
                        460.,
                        color,
                    )
                    .min_w(0.)
                    .shrink()
                    .truncate(),
                );
            if !self.compact && !item.detail.is_empty() {
                line = line.child(label(&item.detail, 12., 430., t.faint));
            }
            list = list.child(
                row().w_full().child(
                    line.child(icon(if open { &i::DOWN } else { &i::RIGHT }, 11.).color(t.faint))
                        .on_press(move |s: &mut Studio| {
                            s.trace_expansion.insert(key, !open);
                        }),
                ),
            );
            if open {
                let status = match item.status {
                    ToolStatus::Running => "Running",
                    ToolStatus::Complete => "Completed",
                    ToolStatus::Failed => "Failed",
                };
                let mut details = format!("{}  ·  {status}", item.tool);
                if self.compact && !item.detail.is_empty() {
                    details.push_str(&format!("  ·  {}", item.detail));
                }
                list = list.child(
                    row()
                        .w_full()
                        .pl(11.)
                        .gap(14.)
                        .pb(5.)
                        .child(el().w(1.).h_full().fill(t.line))
                        .child(
                            t.caption(details)
                                .min_w(0.)
                                .shrink()
                                .wrap()
                                .selectable(true),
                        ),
                );
            }
        }
        Some(list)
    }
}
