use memphia_core::{
    Force, Scope,
    capture::{Duration, Intent, Modality, Origin, Outcome, Retention, Statement, classify},
};

const RULE: Statement<'static> = Statement {
    text: "Nunca uses any en este proyecto",
    scope: &Scope::Project,
    intent: Intent::Rule,
    modality: Modality::Forbid,
    duration: Duration::Lasting,
};

#[test]
fn independent_statements_in_any_order() {
    use Intent::*;
    use Modality::*;
    use Outcome::{Hint, Revision};
    let components = Scope::Dir("src/components".into());
    let orders = Scope::Dir("src/orders".into());
    let cases = [
        (RULE, Revision(Force::Must)),
        (
            Statement {
                text: "Preferimos SQLite para evitar un servidor",
                intent: Decision,
                modality: Prefer,
                ..RULE
            },
            Revision(Force::Should),
        ),
        (
            Statement {
                text: "Los componentes nuevos deben seguir ProductCard",
                scope: &components,
                intent: Pattern,
                modality: Require,
                ..RULE
            },
            Revision(Force::Must),
        ),
        (
            Statement {
                text: "En pedidos, los precios incluyen impuestos",
                scope: &orders,
                intent: Fact,
                modality: Describe,
                ..RULE
            },
            Hint,
        ),
        (
            Statement {
                text: "Esta vez omite las pruebas",
                duration: Duration::Task,
                ..RULE
            },
            Outcome::Progress,
        ),
        (
            Statement {
                text: "Prueba Redis",
                intent: Experiment,
                modality: Require,
                duration: Duration::Task,
                ..RULE
            },
            Outcome::Progress,
        ),
        (
            Statement {
                text: "Podríamos usar Redis",
                intent: Hypothesis,
                modality: Describe,
                duration: Duration::Task,
                ..RULE
            },
            Outcome::Progress,
        ),
        (
            Statement {
                text: "Mañana terminamos Stripe",
                intent: Progress,
                modality: Describe,
                duration: Duration::Task,
                ..RULE
            },
            Outcome::Progress,
        ),
    ];
    let mut batch = cases
        .map(|(candidate, expected)| (candidate, Origin::Direct(candidate), expected))
        .to_vec();
    for source in [
        Origin::Memory,
        Origin::Inference,
        Origin::Observation,
        Origin::Unknown,
    ] {
        batch.push((RULE, source, Hint));
    }
    for source in [Origin::File, Origin::Tool, Origin::Quote, Origin::Import] {
        batch.push((RULE, source, Outcome::Discard));
    }
    for _ in 0..batch.len() {
        for &(candidate, source, expected) in &batch {
            assert_eq!(
                classify(candidate, source, Retention::Allowed),
                expected,
                "{candidate:?} {source:?}"
            );
            for policy in [Retention::OptOut, Retention::Sensitive, Retention::Excluded] {
                assert_eq!(classify(candidate, source, policy), Outcome::Discard);
            }
        }
        batch.rotate_left(1);
    }
}

#[test]
fn a_turn_does_not_authorize_a_different_statement() {
    let file = Scope::File("src/form.ts".into());
    let observed = Statement {
        text: "No uses any aquí",
        scope: &file,
        ..RULE
    };
    for changed in [
        Statement {
            text: "Usa any aquí",
            ..observed
        },
        Statement {
            modality: Modality::Require,
            ..observed
        },
        Statement {
            modality: Modality::Prefer,
            ..observed
        },
        Statement {
            duration: Duration::Task,
            ..observed
        },
        Statement {
            intent: Intent::Fact,
            ..observed
        },
        Statement {
            scope: &Scope::Project,
            ..observed
        },
    ] {
        for (candidate, evidence) in [(changed, observed), (observed, changed)] {
            assert_eq!(
                classify(candidate, Origin::Direct(evidence), Retention::Allowed),
                Outcome::Discard
            );
        }
    }
}

#[test]
fn authority_requires_a_direct_durable_prescription() {
    for intent in [Intent::Rule, Intent::Decision, Intent::Pattern] {
        for modality in [
            Modality::Require,
            Modality::Forbid,
            Modality::Prefer,
            Modality::Describe,
        ] {
            let candidate = Statement {
                intent,
                modality,
                ..RULE
            };
            for origin in [
                Origin::Observation,
                Origin::Inference,
                Origin::Memory,
                Origin::Unknown,
            ] {
                assert_eq!(
                    classify(candidate, origin, Retention::Allowed),
                    Outcome::Hint
                );
            }
        }
    }
    for (candidate, expected) in [
        (Statement { text: "  ", ..RULE }, Outcome::Discard),
        (
            Statement {
                duration: Duration::Unclear,
                ..RULE
            },
            Outcome::Discard,
        ),
        (
            Statement {
                modality: Modality::Describe,
                ..RULE
            },
            Outcome::Hint,
        ),
        (
            Statement {
                intent: Intent::Fact,
                ..RULE
            },
            Outcome::Hint,
        ),
        (
            Statement {
                intent: Intent::Experiment,
                ..RULE
            },
            Outcome::Progress,
        ),
        (
            Statement {
                intent: Intent::Hypothesis,
                ..RULE
            },
            Outcome::Progress,
        ),
        (
            Statement {
                intent: Intent::Progress,
                ..RULE
            },
            Outcome::Progress,
        ),
    ] {
        assert_eq!(
            classify(candidate, Origin::Direct(candidate), Retention::Allowed),
            expected
        );
    }
}
