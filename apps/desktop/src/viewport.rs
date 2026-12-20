use crate::{camera::Metrics, state::Studio, theme::Theme, toolbar};
use rune::{El, el};
pub fn stage(s: &Studio, m: Metrics, t: Theme) -> El {
    let size = m.stage.size();
    let c = s.camera(size);
    let stage = crate::surface::surface(s, m.stage, t);
    let mut wrapper = el()
        .key("canvas")
        .size(size.x, size.y)
        .clip_rounded(0.)
        .child(stage)
        .child(toolbar::tools(s, t, size))
        .child(toolbar::zoom(s, t, size, c.zoom));

    if let Some(id) = s.pinned
        && s.comment.is_none()
    {
        wrapper = wrapper.child(crate::agents::panel(s, id, t, size, true));
    }
    crate::comments::overlay(wrapper, s, t, c, size)
}
