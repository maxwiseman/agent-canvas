//! An editable starter document. Every mark uses ordinary scene nodes and brand inks.
use crate::{
    Contour, Document, Ink, Kind, Layer, Point, Product, Rect, Typography, Vertex, fit_contours,
};
use std::f32::consts::TAU;

fn text(content: &str, rect: Rect, size: f32, weight: u16, tracking: f32, ink: Ink) -> Layer {
    let mut t = Typography::new(content, size);
    t.weight = weight;
    t.tracking = tracking;
    t.line_height = 1.0;
    Layer::new(Kind::Text(t), rect)
        .named(content.replace('\n', " "))
        .painted(ink)
}

fn mark(bounds: Rect, ink: Ink, count: usize, phase: f32) -> Layer {
    // A fan of bent vanes. Each vane is one closed, editable Bézier contour.
    let segment = TAU / count as f32;
    let point = |angle: f32, r: f32| {
        let bend = angle + phase + 0.82 * (r - 0.3);
        let (s, c) = bend.sin_cos();
        let dist = r * (1. + 0.17 * (2. * angle + 0.5).sin() + 0.055 * (3. * angle + 0.6).sin());
        Point::new(c * dist + 0.14 * r * r, s * dist + 0.17 * c * dist)
    };
    let mut paths = Vec::new();
    for i in 0..count {
        let a = i as f32 * segment;
        let b = a + segment * 0.64;
        let start = point(a, 0.29);
        let end = point(a, 1.);
        let end2 = point(b, 1.);
        let start2 = point(b, 0.29);
        let mut c = Contour::polygon([start, end, end2, start2], true);
        c.vertices[0].outgoing = point(a - 0.18, 0.52);
        c.vertices[1].incoming = point(a - 0.10, 0.87);
        c.vertices[2].outgoing = point(b - 0.10, 0.87);
        c.vertices[3].incoming = point(b - 0.18, 0.52);
        paths.push(c);
    }
    fit_contours(&mut paths);
    Layer::new(
        Kind::Vector {
            paths: paths.into(),
        },
        bounds,
    )
    .named("Orbit")
    .painted(ink)
}

fn burst(bounds: Rect, ink: Ink) -> Layer {
    let mut paths = Vec::new();
    for k in 0..12 {
        let theta = k as f32 * TAU / 12.;
        let mut vertices = Vec::new();
        for (x, y) in [(0.04, -0.048), (0.48, -0.048), (0.48, 0.048), (0.04, 0.048)] {
            vertices.push(Vertex::corner(
                Point::new(x, y).rotate(theta) + Point::new(0.5, 0.5),
            ));
        }
        paths.push(Contour {
            vertices,
            closed: true,
        });
    }
    Layer::new(
        Kind::Vector {
            paths: paths.into(),
        },
        bounds,
    )
    .named("Sunburst")
    .painted(ink)
}

fn bars(r: Rect, ink: Ink) -> Layer {
    let mut paths = Vec::new();
    let mut x = 0.;
    for i in 0..62 {
        let w = [2., 5., 1., 2., 3., 7., 1., 3., 1., 2., 1., 5., 6.][i % 13];
        paths.push(Contour::polygon(
            [
                Point::new(x, 0.),
                Point::new(x + w, 0.),
                Point::new(x + w, 1.),
                Point::new(x, 1.),
            ],
            true,
        ));
        x += w + [3., 2., 6., 2., 2., 4., 1.][i % 7];
    }
    fit_contours(&mut paths);
    Layer::new(
        Kind::Vector {
            paths: paths.into(),
        },
        r,
    )
    .named("Barcode")
    .painted(ink)
}

pub fn festival() -> Document {
    let r = Rect::new;
    let mut doc = Document::new("Forma Festival");
    doc.pages[0].name = "Campaign".into();
    let blue = doc.add_color("Ultramarine", 0x2038ED);
    let paper = doc.add_color("Paper", 0xF9F6EC);
    let orange = doc.add_color("Tangerine", 0xFF612C);
    let black = doc.add_color("Ink", 0x141415);
    let mut poster = Layer::new(Kind::Frame, r(0., 0., 720., 1020.))
        .named("Poster")
        .painted(paper);
    poster.product = Some(Product::Poster);
    poster.children = vec![
        mark(r(39., 242., 638., 592.), blue, 42, -0.68),
        text("Forma", r(24., 1., 611., 217.), 208., 700, -11.8, black).named("Wordmark"),
        text("®", r(618., 28., 79., 86.), 74., 500, -4., black).named("Registered"),
        Layer::new(Kind::Rectangle, r(38., 871., 644., 2.))
            .named("Rule")
            .painted(black),
        text(
            "Design\nFestival",
            r(35., 892., 242., 108.),
            49.,
            700,
            -2.8,
            black,
        ),
        text(
            "16—18 Oct\n2026",
            r(300., 900., 206., 80.),
            34.,
            500,
            -1.4,
            black,
        )
        .named("Dates"),
        text(
            "Milan\nItaly",
            r(527., 900., 134., 80.),
            34.,
            500,
            -1.4,
            black,
        )
        .named("Location"),
    ];
    let mut tile = Layer::new(Kind::Frame, r(792., 0., 624., 624.))
        .named("Social post")
        .painted(blue);
    tile.product = Some(Product::Social);
    tile.children = vec![
        text("Forma®", r(30., 18., 239., 70.), 57., 700, -2.5, paper).named("Wordmark"),
        text("Milan, IT", r(476., 33., 130., 34.), 29., 500, -1., paper).named("Location"),
        mark(r(105., 104., 408., 393.), paper, 26, 1.3),
        text(
            "Design Festival",
            r(30., 533., 515., 77.),
            60.,
            600,
            -2.4,
            paper,
        ),
        burst(r(527., 532., 67., 67.), paper),
    ];
    let mut ticket = Layer::new(Kind::Frame, r(792., 697., 624., 323.))
        .named("Festival pass")
        .painted(orange);
    ticket.product = Some(Product::Pass);
    ticket.children = vec![
        burst(r(25., 25., 57., 57.), black),
        text("Forma®", r(96., 26., 232., 61.), 47., 700, -2., black),
        text(
            "All access",
            r(25., 109., 488., 108.),
            94.,
            600,
            -4.2,
            black,
        ),
        text(
            "16—18 Oct 2026",
            r(31., 260., 236., 39.),
            27.,
            500,
            -1.,
            black,
        ),
        text("№ 0048", r(357., 260., 132., 39.), 27., 500, -1., black),
        Layer::new(Kind::Rectangle, r(498., 0., 126., 323.))
            .named("Stub")
            .painted(paper),
        {
            let mut code = bars(r(429., 122., 265., 78.), black);
            code.rotation = 90.;
            code
        },
    ];
    // Store in paint order, frontmost last.
    for frame in [ticket, tile, poster] {
        doc.insert(1, frame).unwrap();
    }
    let mut merch = Layer::page("Apparel");
    merch.id = doc.reserve_id();
    let page_id = merch.id;
    doc.pages.push(merch);
    let mut tee = Product::TShirt.frame(Point::ZERO);
    tee.fill = Some(paper);
    tee.children = vec![
        text("Forma®", r(361., 314., 490., 149.), 134., 700, -7., blue).named("Wordmark"),
        mark(r(382., 471., 432., 417.), blue, 38, -0.85),
        text(
            "Design Festival   /   Milano 2026",
            r(399., 930., 420., 35.),
            27.,
            500,
            -0.6,
            blue,
        )
        .named("Caption"),
    ];
    let mut hoodie = Product::Hoodie.frame(Point::new(1320., 0.));
    hoodie.fill = Some(blue);
    hoodie.children = vec![
        mark(r(419., 428., 358., 292.), paper, 35, 1.1),
        text("Forma®", r(508., 730., 202., 59.), 53., 700, -2.6, paper).named("Wordmark"),
    ];
    doc.insert(page_id, hoodie).unwrap();
    doc.insert(page_id, tee).unwrap();
    doc.design_md="# Forma Festival\n\nUse bold, tight typography and one large Orbit per composition. Leave breathing room around the mark. Set campaign details in medium weight. Use Tangerine for passes and Ultramarine for the main identity.".into();
    for check in [
        crate::lint::Check::Palette,
        crate::lint::Check::MinimumText { px: 22. },
        crate::lint::Check::WithinFrame,
        crate::lint::Check::Typeface {
            family: "Helvetica Neue".into(),
        },
    ] {
        doc.add_rule(crate::lint::RuleSpec::new(check)).unwrap();
    }
    // The mark is a component family. Its source artwork is editable on
    // a separate page and all variants can be placed on any deliverable.
    let mut library = Layer::page("Brand assets");
    library.id = doc.reserve_id();
    let page = library.id;
    doc.pages.push(library);
    for (i, (name, color)) in [("Primary", blue), ("Ink", black), ("Reversed", paper)]
        .into_iter()
        .enumerate()
    {
        let mut source = Layer::new(Kind::Component, r(i as f32 * 435., 0., 355., 320.))
            .named(format!("Forma / {name}"));
        source.fill = None;
        source
            .children
            .push(mark(r(0., 0., 355., 320.), color, 38, -0.85));
        let id = doc.insert(page, source).unwrap();
        doc.register_logo(id, "Forma", name).unwrap();
    }
    doc
}
