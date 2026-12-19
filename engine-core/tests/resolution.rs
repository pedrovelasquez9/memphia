use memphia_core::{Budget, BudgetTooSmall, Force, Rule, Scope, resolve, validate};

fn unit(id: i64, force: Force, scope: Scope) -> Rule {
    Rule {
        direct_client: None,
        kind: "constraint".into(),
        id,
        revision: 1,
        body: "á".into(),
        force,
        active: true,
        validity: Default::default(),
        scopes: vec![scope],
    }
}
#[test]
fn specificity_and_order() {
    let mut rules = [
        unit(4, Force::Must, Scope::Project),
        unit(3, Force::Must, Scope::Dir("src".into())),
        unit(1, Force::Should, Scope::File("src/a/x".into())),
        unit(5, Force::Must, Scope::File("src/a/x".into())),
        unit(2, Force::Must, Scope::Project),
        unit(6, Force::Must, Scope::Project),
    ];
    rules[0].scopes.push(Scope::Dir("src/a".into()));
    rules[5].active = false;
    for _ in 0..rules.len() {
        rules.rotate_left(1);
        let d = resolve(&rules, "src/a/x", Budget::default(), |_| 100).unwrap();
        assert_eq!(
            d.items.iter().map(|r| r.id).collect::<Vec<_>>(),
            [5, 4, 3, 2, 1]
        );
        assert_eq!(d.reasons[&4], "matched_dir");
        assert_eq!(d.reasons[&6], "inactive");
    }
}
#[test]
fn exact_limits_and_no_should_after_missing_must() {
    let rules = [
        unit(1, Force::Must, Scope::Project),
        unit(2, Force::Should, Scope::Project),
    ];
    let measure = |d: &memphia_core::Decision| {
        10 + d
            .items
            .iter()
            .map(|r| if r.force == Force::Must { 20 } else { 1 })
            .sum::<usize>()
    };
    for (bytes, tokens, count) in [(31, 11, 2), (31, 10, 1), (30, 11, 1), (29, 11, 0)] {
        let d = resolve(&rules, "x", Budget { bytes, tokens }, measure).unwrap();
        assert_eq!(d.items.len(), count);
        assert_eq!(d.missing_must, usize::from(count == 0));
    }
    assert_eq!(
        resolve(
            &rules,
            "x",
            Budget {
                bytes: 9,
                tokens: 600
            },
            measure
        )
        .unwrap_err(),
        BudgetTooSmall
    );
}
#[test]
fn text_limits() {
    assert!(validate(&"á🦀".repeat(200)).is_ok());
    assert!(validate(&"á🦀".repeat(201)).is_err());
    for body in ["", "  ", "a\nb", "token = abc"] {
        assert!(validate(body).is_err());
    }
}

#[test]
fn literal_evidence() {
    use memphia_core::{Issue, Validity, match_fragment};
    assert_eq!(Validity::assess([]), Validity::NotCheckable);
    assert_eq!(
        Validity::assess([
            match_fragment("a\r\nb", "a\nb"),
            match_fragment("a\rb", "a\nb")
        ]),
        Validity::Current
    );
    assert_eq!(
        Validity::assess([Ok(()), match_fragment("a b", "a  b")]),
        Validity::NeedsReview(Issue::MissingFragment)
    );
    assert_eq!(
        Validity::assess([Err(Issue::ReadError)]),
        Validity::NeedsReview(Issue::ReadError)
    );
}

#[test]
fn exact_command_and_case() {
    use memphia_core::{Target, simple_command};
    let r = unit(1, Force::Must, Scope::Command("pnpm test".into()));
    assert!(r.applicable(Target::Command(
        &simple_command("pnpm test --filter web").unwrap()
    )));
    assert!(!r.applicable(Target::Command(&simple_command("pnpm testamento").unwrap())));
    assert!(!r.applicable(Target::Command(&["pnpm test".into()])));
    let f = unit(2, Force::Must, Scope::Dir("Src".into()));
    assert!(f.applicable(Target::Path("src/x", true)));
    assert!(!f.applicable(Target::Path("src/x", false)));
}
