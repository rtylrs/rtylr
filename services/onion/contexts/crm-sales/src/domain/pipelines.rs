use super::{trim, SalesError};
use voxie_contracts::contracts::crm::sales::v1::types::{PipelineFields, StageFields};

pub fn defaults() -> PipelineFields {
    PipelineFields {
        name: "Sales".into(),
        stages: [
            ("Qualified", 10, "open"),
            ("Meeting", 25, "open"),
            ("Proposal", 50, "open"),
            ("Negotiation", 75, "open"),
            ("Won", 100, "won"),
            ("Lost", 0, "lost"),
        ]
        .into_iter()
        .map(|(name, probability, kind)| StageFields {
            id: None,
            name: name.into(),
            probability,
            kind: kind.into(),
        })
        .collect(),
    }
}
pub fn normalize(p: &mut PipelineFields) -> Result<(), SalesError> {
    let invalid = |s: &str| SalesError::Invalid(s.into());
    p.name = trim(&p.name, 100);
    if p.name.is_empty() {
        return Err(invalid("a pipeline needs a name"));
    }
    if p.stages.len() > 20 {
        return Err(invalid("a pipeline can have at most 20 stages"));
    }
    let (mut open, mut won, mut lost) = (0, 0, 0);
    for s in &mut p.stages {
        s.id = s.id.filter(|id| *id > 0);
        s.name = trim(&s.name, 100);
        if s.name.is_empty() {
            return Err(invalid("every stage needs a name"));
        }
        match s.kind.as_str() {
            "open" => open += 1,
            "won" => {
                s.probability = 100;
                won += 1;
            }
            "lost" => {
                s.probability = 0;
                lost += 1;
            }
            other => return Err(invalid(&format!("unknown stage kind {other:?}"))),
        }
        if !(0..=100).contains(&s.probability) {
            return Err(invalid("stage probability must be between 0 and 100"));
        }
    }
    if open == 0 || won != 1 || lost != 1 {
        return Err(invalid(
            "a pipeline needs open stages and exactly one won and one lost stage",
        ));
    }
    Ok(())
}
