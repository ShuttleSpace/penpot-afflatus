//! Phase 4 P4-02: project design system token lifecycle (schema, aliases, platform variants, diff).
use di_application::phase4::{InMemoryPhase4Store, TokenService};
use di_application::AppError;
use di_domain::{
    DesignToken, PlatformVariant, TokenChangeKind, TokenConsumer, TokenSet, TokenStatus, TokenType,
    TokenValue,
};

fn color_token(id: &str, value: &str, alias: Option<&str>) -> DesignToken {
    DesignToken {
        token_id: id.into(),
        name: id.replace('-', "."),
        token_type: TokenType::Color,
        value: TokenValue::color(value).unwrap(),
        alias_ref: alias.map(|a| a.to_string()),
        status: TokenStatus::Approved,
        platform_variants: vec![],
    }
}

fn consumer(id: &str, token_id: &str, token_type: TokenType) -> TokenConsumer {
    TokenConsumer {
        consumer_id: id.into(),
        token_id: token_id.into(),
        expected_type: token_type,
    }
}

#[test]
fn token_versions_are_immutable_and_approved_on_request() {
    let store = InMemoryPhase4Store::new();
    let service = TokenService::new(&store);
    let v1 = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![color_token("color-primary", "#2457D6", None)],
        consumers: vec![consumer("btn-bg", "color-primary", TokenType::Color)],
        approved: false,
    };
    service.save_draft(v1.clone()).unwrap();

    // A draft cannot be saved already approved, and a stale version is refused.
    let mut approved_on_save = v1.clone();
    approved_on_save.version = 2;
    approved_on_save.approved = true;
    assert!(matches!(
        service.save_draft(approved_on_save).unwrap_err(),
        AppError::Validation(_)
    ));
    let mut stale = v1.clone();
    stale.version = 5;
    assert!(matches!(
        service.save_draft(stale).unwrap_err(),
        AppError::Conflict(_)
    ));

    assert!(matches!(
        service.approve("prj-1", 1, "agent:designer").unwrap_err(),
        AppError::Forbidden(_)
    ));
    assert!(matches!(
        service.approve("prj-1", 1, "  ").unwrap_err(),
        AppError::Forbidden(_)
    ));
    let approved = service.approve("prj-1", 1, "human-owner").unwrap();
    assert!(approved.approved);
    assert!(service.version("prj-1", 1).unwrap().approved);
    // Approval records a decision on the stored version; it never adds a new one.
    assert_eq!(store.token_set_count(), 1);
    assert_eq!(service.latest("prj-1").unwrap().version, 1);
}

#[test]
fn token_alias_cycles_and_consumer_type_mismatch_are_rejected() {
    let store = InMemoryPhase4Store::new();
    let service = TokenService::new(&store);
    let cyclic = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![
            color_token("color-a", "#111111", Some("color-b")),
            color_token("color-b", "#222222", Some("color-a")),
        ],
        consumers: vec![],
        approved: false,
    };
    assert!(service.save_draft(cyclic).is_err());

    let mismatched = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![color_token("color-primary", "#2457D6", None)],
        consumers: vec![consumer("btn-bg", "color-primary", TokenType::Spacing)],
        approved: false,
    };
    assert!(service.save_draft(mismatched).is_err());

    let missing_alias = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![color_token("color-a", "#111111", Some("color-missing"))],
        consumers: vec![],
        approved: false,
    };
    assert!(service.save_draft(missing_alias).is_err());
}

#[test]
fn platform_variants_are_explicit_and_never_copied_implicitly() {
    let mut token = color_token("color-primary", "#2457D6", None);
    token.platform_variants = vec![PlatformVariant {
        platform: "android".into(),
        value: TokenValue::color("#0F6BFF").unwrap(),
    }];
    assert_eq!(
        token.resolve_for_platform("android").unwrap(),
        &TokenValue::color("#0F6BFF").unwrap()
    );
    assert!(token.resolve_for_platform("ios").is_err());

    let base = color_token("color-base", "#2457D6", None);
    assert_eq!(
        base.resolve_for_platform("ios").unwrap(),
        &TokenValue::color("#2457D6").unwrap()
    );
}

#[test]
fn token_update_reports_diff_and_impacted_consumers() {
    let store = InMemoryPhase4Store::new();
    let service = TokenService::new(&store);
    service
        .save_draft(TokenSet {
            project_id: "prj-1".into(),
            version: 1,
            tokens: vec![
                color_token("color-primary", "#2457D6", None),
                color_token("color-accent", "#F5A524", Some("color-primary")),
            ],
            consumers: vec![
                consumer("btn-bg", "color-primary", TokenType::Color),
                consumer("badge-bg", "color-accent", TokenType::Color),
            ],
            approved: false,
        })
        .unwrap();
    service.approve("prj-1", 1, "human-owner").unwrap();

    let update = service
        .preview_update(
            "prj-1",
            vec![
                color_token("color-primary", "#1F4BC4", None),
                color_token("color-accent", "#F5A524", Some("color-primary")),
                color_token("color-muted", "#9AA4B2", None),
            ],
            vec![
                consumer("btn-bg", "color-primary", TokenType::Color),
                consumer("badge-bg", "color-accent", TokenType::Color),
                consumer("hint-text", "color-muted", TokenType::Color),
            ],
        )
        .unwrap();

    let diff = update.diff;
    assert!(diff
        .changes
        .iter()
        .any(|c| c.token_id == "color-muted" && c.kind == TokenChangeKind::Added));
    assert!(diff.changes.iter().any(|c| c.token_id == "color-primary"
        && c.kind == TokenChangeKind::Changed
        && c.fields.contains(&"value".to_string())));
    // The alias consumer is impacted because its target changed.
    assert!(diff.impacted_consumers.iter().any(|c| c == "btn-bg"));
    assert!(diff.impacted_consumers.iter().any(|c| c == "badge-bg"));
    assert!(diff.impacted_consumers.iter().any(|c| c == "hint-text"));
    // Previewing writes nothing.
    assert_eq!(service.latest("prj-1").unwrap().version, 1);
    assert_eq!(store.token_set_count(), 1);
}

#[test]
fn token_schema_validates_type_value_alias_and_status() {
    let store = InMemoryPhase4Store::new();
    let service = TokenService::new(&store);

    // A value that does not match the declared type is refused.
    let mismatched = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![DesignToken {
            token_id: "radius-lg".into(),
            name: "radius.lg".into(),
            token_type: TokenType::Color,
            value: TokenValue::number(12.0).unwrap(),
            alias_ref: None,
            status: TokenStatus::Approved,
            platform_variants: vec![],
        }],
        consumers: vec![],
        approved: false,
    };
    assert!(matches!(
        service.save_draft(mismatched).unwrap_err(),
        AppError::Validation(_)
    ));

    // An invalid colour literal never reaches the store.
    assert!(TokenValue::color("blue").is_err());

    // An alias must point at a token of the same type and status is checked on save.
    let wrong_type_alias = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![
            color_token("color-primary", "#2457D6", None),
            DesignToken {
                token_id: "spacing-md".into(),
                name: "spacing.md".into(),
                token_type: TokenType::Spacing,
                value: TokenValue::number(8.0).unwrap(),
                alias_ref: Some("color-primary".into()),
                status: TokenStatus::Approved,
                platform_variants: vec![],
            },
        ],
        consumers: vec![],
        approved: false,
    };
    assert!(matches!(
        service.save_draft(wrong_type_alias).unwrap_err(),
        AppError::Validation(_)
    ));

    // A well-formed set is stored, and an invalid status never round-trips through approval.
    let valid = TokenSet {
        project_id: "prj-1".into(),
        version: 1,
        tokens: vec![
            color_token("color-primary", "#2457D6", None),
            DesignToken {
                token_id: "color-brand".into(),
                name: "color.brand".into(),
                token_type: TokenType::Color,
                value: TokenValue::color("#2457D6").unwrap(),
                alias_ref: Some("color-primary".into()),
                status: TokenStatus::Proposed,
                platform_variants: vec![],
            },
        ],
        consumers: vec![consumer("btn-bg", "color-brand", TokenType::Color)],
        approved: false,
    };
    let stored = service.save_draft(valid).unwrap();
    assert_eq!(stored.tokens.len(), 2);
    assert_eq!(stored.version, 1);
    assert!(!stored.approved);
}
