//! A trainer sees prior failures. Each new designer gets the brief, guide and
//! assets without any previous attempts. A rule records evidence. A draft
//! can always land for review without claiming the lesson was verified.
use crate::{
    Document, Editor, Id, Kind, Layer, Point, Product,
    lint::{Report, Rule, RuleSpec},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    /// Product on which the issue was observed.
    pub example: Id,
    pub feedback: String,
    pub brief: String,
    pub rule: RuleSpec,
}

#[derive(Clone, Debug, Serialize)]
pub struct Evaluation {
    pub target: Report,
    pub other_rules: Vec<Report>,
    pub passed: bool,
}

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub original: Report,
    pub reproduced: bool,
    pub attempts: Vec<Evaluation>,
    pub accepted: Option<Id>,
    pub review: Option<Id>,
}

pub struct Brief<'a> {
    pub prompt: &'a str,
    pub guide: &'a str,
    pub product: Product,
    pub colors: &'a [crate::Swatch],
    pub rules: &'a [Rule],
    pub components: Vec<&'a Layer>,
}

pub trait Trainer {
    fn revise(
        &mut self,
        guide: &str,
        lesson: &Lesson,
        original: &Report,
        last: Option<&Evaluation>,
    ) -> Result<String, String>;
}
pub trait Designer {
    fn design(&mut self, brief: Brief<'_>) -> Result<Layer, String>;
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub guide: String,
    pub design: Layer,
}

impl Editor {
    /// Retain the last candidate for review if the check never passes.
    pub fn train(
        &mut self,
        lesson: &Lesson,
        limit: usize,
        trainer: &mut impl Trainer,
        designer: &mut impl Designer,
    ) -> Result<Outcome, String> {
        if limit == 0
            || lesson.feedback.trim().is_empty()
            || lesson.brief.trim().is_empty()
            || !lesson.rule.valid()
        {
            return Err(
                "Provide feedback, a design brief, a valid check and an attempt budget.".into(),
            );
        }
        let page = self
            .scene
            .doc
            .page_of(lesson.example)
            .ok_or("Missing example.")?;
        let reference = page.get(lesson.example).unwrap();
        let product = reference.product.ok_or("Train against a product.")?;
        let bounds = page.content_bounds().unwrap_or(reference.bounds);
        let page = page.id;
        let mut trial = self.scene.doc.clone();
        let id = if let Some(r) = trial.rules.iter_mut().find(|r| r.spec == lesson.rule) {
            r.enabled = true;
            r.id
        } else {
            trial.add_rule(lesson.rule.clone())?
        };
        let regression = trial.rules.iter().find(|r| r.id == id).unwrap();
        let original = trial.evaluate_raw(regression, Some(lesson.example));
        let reproduced = !original.findings.is_empty()
            && !matches!(lesson.rule.check, crate::lint::Check::Review { .. });
        let mut outcome = Outcome {
            original,
            reproduced,
            attempts: Vec::new(),
            accepted: None,
            review: None,
        };
        let mut guide = trial.design_md.clone();
        for attempt in 1..=limit {
            guide = trainer.revise(&guide, lesson, &outcome.original, outcome.attempts.last())?;
            if guide.trim().is_empty() {
                return Err("The revised design guide is empty.".into());
            }
            let mut next = designer.design(Brief {
                prompt: &lesson.brief,
                product,
                guide: &guide,
                colors: &trial.swatches,
                rules: &trial.rules,
                components: trial.components(),
            })?;
            if next.product != Some(product)
                || !matches!(next.kind, Kind::Frame)
                || next.hidden
                || next.opacity <= 0.
            {
                return Err(
                    "The designer must return a visible frame of the requested product type."
                        .into(),
                );
            }
            let mut candidate = trial.clone();
            candidate.design_md = guide.clone();
            let origin = Point::new(bounds.right() + 96., bounds.y);
            next.bounds = next.bounds.translated(origin - next.bounds.origin());
            let output = candidate.insert(page, next)?;
            candidate.get_mut(output).unwrap().reflow();
            candidate.validate()?;
            let mut evaluation = evaluate(&candidate, regression, output);
            evaluation.passed &= reproduced;
            let passed = evaluation.passed;
            outcome.attempts.push(evaluation);
            if passed || attempt == limit || !reproduced {
                self.edit(
                    if passed {
                        "Train design rule"
                    } else {
                        "Training draft for review"
                    },
                    |s| {
                        s.doc = candidate;
                        s.go_to(page);
                        s.select(output, false);
                        Ok(())
                    },
                )?;
                if passed {
                    outcome.accepted = Some(output);
                } else {
                    outcome.review = Some(output);
                }
                break;
            }
        }
        Ok(outcome)
    }

    /// Replay captured one-shot outputs with no model or network dependency.
    pub fn replay(&mut self, lesson: &Lesson, attempts: Vec<Attempt>) -> Result<Outcome, String> {
        struct Revisions(std::vec::IntoIter<String>);
        struct Designs(std::vec::IntoIter<Layer>);
        impl Trainer for Revisions {
            fn revise(
                &mut self,
                _: &str,
                _: &Lesson,
                _: &Report,
                _: Option<&Evaluation>,
            ) -> Result<String, String> {
                self.0.next().ok_or_else(|| "Missing revision.".into())
            }
        }
        impl Designer for Designs {
            fn design(&mut self, _: Brief<'_>) -> Result<Layer, String> {
                self.0.next().ok_or_else(|| "Missing trial.".into())
            }
        }
        let count = attempts.len();
        let (guides, designs): (Vec<_>, Vec<_>) =
            attempts.into_iter().map(|v| (v.guide, v.design)).unzip();
        self.train(
            lesson,
            count,
            &mut Revisions(guides.into_iter()),
            &mut Designs(designs.into_iter()),
        )
    }
}

fn evaluate(doc: &Document, regression: &Rule, output: Id) -> Evaluation {
    // Measure the actual regression, independently of advisory exceptions.
    let target = doc.evaluate_raw(regression, Some(output));
    let other_rules: Vec<Report> = doc
        .rules
        .iter()
        .filter(|r| r.enabled && r.id != regression.id)
        .map(|r| doc.evaluate(r, Some(output)))
        .collect();
    let passed = target.passed();
    Evaluation {
        target,
        other_rules,
        passed,
    }
}
