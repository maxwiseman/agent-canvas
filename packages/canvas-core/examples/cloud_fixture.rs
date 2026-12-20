//! Synthetic project shared by the desktop, API integration tests, and agents.
use canvas_core::{Anchor, Note, Point};

fn main() {
    let mut doc = canvas_core::example::festival();
    let designer = doc.add_agent("Pip".into(), false, 8);
    let trainer = doc.add_agent("Scout".into(), true, 38);
    let anchor = Anchor::at(&doc.pages[0], Point::new(207., 460.), 0.);
    doc.comment(
        designer,
        anchor,
        "Please change the name of the selected layer to Orbit Study. Leave everything else alone."
            .into(),
    )
    .unwrap();
    doc.agent_mut(trainer).unwrap().notes.push(Note{pause:None,trace:vec![],
        text:"The smallest poster type is too small. Require at least 48px for all text on posters. Learn that rule and make another festival poster.".into(),
        context:"Campaign / Poster".into(),layer:Some(20),feedback:true,answer:None,pin:None,
    });
    println!("{}", serde_json::to_string(&doc).unwrap());
}
