//! Phase 4 P4-01/P4-02: direction proposals (provenance + approval boundary) and token lifecycle.
use chrono::{TimeZone, Utc};
use di_application::phase4::{DirectionService, InMemoryPhase4Store, TokenService};
use di_application::{AppError, FixedClock};
use di_domain::{
    DesignToken, PlatformVariant, TokenChangeKind, TokenConsumer, TokenSet, TokenStatus, TokenType,
    TokenValue,
};
use di_intelligence::{DirectionDecision, DirectionStatus, Inference, ReferenceCaseLanguage};

fn clock() -> Box<FixedClock> {
    Box::new(FixedClock(
        Utc.with_ymd_and_hms(2026, 12, 21, 0, 0, 0).unwrap(),
    ))
}

fn decision(id: &str, evidence: &[&str], gap: Option<&str>) -> DirectionDecision {
    DirectionDecision {
        decision_id: id.into(),
        statement: format!("decision {id}"),
        evidence_refs: evidence.iter().map(|s| s.to_string()).collect(),
        evidence_gap_reason: gap.map(|s| s.to_string()),
    }
}

#[test]
fn agent_can_only_propose_and_human_approves() {
    let store = InMemoryPhase4Store::new();
    let service = DirectionService::new(&store, clock());
    let proposal = service
        .propose(
            "prj-1",
            "Calm utility",
            "quiet surfaces, one accent",
            vec!["brand blue is #2457D6".into()],
            vec!["users prefer density".into()],
            vec![Inference {
                inference_id: "inf-1".into(),
                statement: "cards read better with 16pt gaps".into(),
                confidence: 0.6,
                evidence_refs: vec!["ev-1".into()],
                gap_reason: None,
            }],
            vec![decision("dec-1", &["ev-1"], None)],
            vec![],
            None,
            "agent:planner",
        )
        .unwrap();
    assert_eq!(proposal.status, DirectionStatus::Proposed);
    assert_eq!(proposal.approved_by, None);

    // The proposing agent identity cannot approve its own proposal.
    let err = service.approve(&proposal.id, "agent:planner").unwrap_err();
    assert!(matches!(err, AppError::Forbidden(_)));
    assert_eq!(
        service.get(&proposal.id).unwrap().status,
        DirectionStatus::Proposed
    );

    let approved = service.approve(&proposal.id, "human-designer").unwrap();
    assert_eq!(approved.status, DirectionStatus::Approved);
    assert_eq!(approved.approved_by.as_deref(), Some("human-designer"));
    assert!(approved.approved_at.is_some());
    assert_eq!(service.approved("prj-1").unwrap().unwrap().id, proposal.id);
}

#[test]
fn decisions_need_evidence_or_a_recorded_gap() {
    let store = InMemoryPhase4Store::new();
    let service = DirectionService::new(&store, clock());
    let err = service
        .propose(
            "prj-1",
            "Unbacked",
            "minimal",
            vec![],
            vec![],
            vec![],
            vec![decision("dec-1", &[], None)],
            vec![],
            None,
            "human-designer",
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));

    let ok = service
        .propose(
            "prj-1",
            "Backed",
            "minimal",
            vec![],
            vec![],
            vec![],
            vec![decision("dec-1", &[], Some("no reference capture yet"))],
            vec![],
            None,
            "human-designer",
        )
        .unwrap();
    assert_eq!(
        ok.decisions[0].evidence_gap_reason.as_deref(),
        Some("no reference capture yet")
    );
}

#[test]
fn facts_assumptions_and_inferences_stay_separate() {
    let store = InMemoryPhase4Store::new();
    let service = DirectionService::new(&store, clock());
    let err = service
        .propose(
            "prj-1",
            "Mixed",
            "minimal",
            vec!["the accent is blue".into()],
            vec!["the accent is blue".into()],
            vec![],
            vec![],
            vec![],
            None,
            "human-designer",
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));
}

#[test]
fn mixed_reference_visual_languages_require_a_reason() {
    let store = InMemoryPhase4Store::new();
    let service = DirectionService::new(&store, clock());
    let cases = vec![
        ReferenceCaseLanguage {
            case_id: "case-1".into(),
            visual_language: "swiss-grid".into(),
        },
        ReferenceCaseLanguage {
            case_id: "case-2".into(),
            visual_language: "neo-brutalist".into(),
        },
    ];
    let err = service
        .propose(
            "prj-1",
            "Mix",
            "mixed",
            vec![],
            vec![],
            vec![],
            vec![],
            cases.clone(),
            None,
            "human-designer",
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));

    let ok = service
        .propose(
            "prj-1",
            "Mix",
            "mixed",
            vec![],
            vec![],
            vec![],
            vec![],
            cases,
            Some("grid from case-1, type scale from case-2".into()),
            "human-designer",
        )
        .unwrap();
    assert_eq!(
        ok.mix_reason.as_deref(),
        Some("grid from case-1, type scale from case-2")
    );
}

#[test]
fn superseded_direction_keeps_its_snapshot() {
    let store = InMemoryPhase4Store::new();
    let service = DirectionService::new(&store, clock());
    let first = service
        .propose(
            "prj-1",
            "First",
            "minimal",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
            "human-designer",
        )
        .unwrap();
    service.approve(&first.id, "human-owner").unwrap();
    service.supersede(&first.id).unwrap();

    let second = service
        .propose(
            "prj-1",
            "Second",
            "expressive",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
            "human-designer",
        )
        .unwrap();
    assert_eq!(second.version, 2);

    let versions: Vec<u32> = service
        .list("prj-1")
        .unwrap()
        .iter()
        .map(|p| p.version)
        .collect();
    assert_eq!(versions, vec![1, 2]);
    let first_again = service.get(&first.id).unwrap();
    assert_eq!(first_again.status, DirectionStatus::Superseded);
    assert_eq!(first_again.approved_by.as_deref(), Some("human-owner"));
    assert!(service.approved("prj-1").unwrap().is_none());
}

// --- P4-01 E2E: Brief + Research Board feed a direction proposal, human approves it. ---

fn migrations_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

#[test]
fn brief_and_research_board_feed_an_approved_direction() {
    use di_application::phase3::ResearchBoardService;
    use di_domain::EntityKind;
    use di_workbench::phase2::Workspace;

    let workspace = Workspace::in_memory(&migrations_dir()).unwrap();
    let project = workspace.create_project("P4 Direction E2E").unwrap();
    let brief = workspace
        .save_brief(
            &project.id,
            "human-designer",
            vec!["brand blue is #2457D6".into()],
            vec!["users prefer density".into()],
            vec!["no dark mode evidence".into()],
            None,
        )
        .unwrap();

    let board = ResearchBoardService::new(workspace.store(), clock());
    let run = board
        .start_run(
            project.id.as_str(),
            serde_json::json!({"q": "checkout references"}),
        )
        .unwrap();
    let case = board
        .append_result(
            &run.id,
            EntityKind::Screen,
            "ref-checkout-1",
            "Dense checkout",
            vec![],
            0.8,
            serde_json::json!({"lexical": 0.8}),
            serde_json::json!({"visual_language": "swiss-grid"}),
        )
        .unwrap();

    let service = DirectionService::new(InMemoryPhase4Store::new(), clock());
    let proposal = service
        .propose(
            project.id.as_str(),
            "Dense checkout direction",
            "swiss-grid",
            brief.facts.clone(),
            brief.assumptions.clone(),
            vec![],
            vec![decision("dec-1", &[case.id.as_str()], None)],
            vec![ReferenceCaseLanguage {
                case_id: case.id.clone(),
                visual_language: "swiss-grid".into(),
            }],
            None,
            "agent:planner",
        )
        .unwrap();
    assert_eq!(proposal.status, DirectionStatus::Proposed);
    // Facts come from the brief and are never restated as assumptions.
    assert_eq!(proposal.facts, brief.facts);
    assert_eq!(proposal.decisions[0].evidence_refs, vec![case.id.clone()]);

    let approved = service.approve(&proposal.id, "human-designer").unwrap();
    assert_eq!(approved.status, DirectionStatus::Approved);
    assert_eq!(approved.approved_by.as_deref(), Some("human-designer"));
}

#[test]
fn phase4_directions_and_tokens_persist_across_restart() {
    use di_workbench::phase2::Workspace;
    use tempfile::tempdir;

    let root = tempdir().unwrap();
    let db = root.path().join("diw.sqlite");
    let workspace = Workspace::open(&db, &migrations_dir()).unwrap();
    let project = workspace.create_project("P4 Persistence").unwrap();

    let proposal = workspace
        .directions()
        .propose(
            project.id.as_str(),
            "Persisted direction",
            "quiet grid",
            vec!["brand blue is #2457D6".into()],
            vec![],
            vec![],
            vec![decision("dec-1", &["ev-1"], None)],
            vec![],
            None,
            "agent:planner",
        )
        .unwrap();
    workspace
        .directions()
        .approve(&proposal.id, "human-owner")
        .unwrap();
    let v1 = TokenSet {
        project_id: project.id.to_string(),
        version: 1,
        tokens: vec![],
        consumers: vec![],
        approved: false,
    };
    workspace.tokens().save_draft(v1).unwrap();
    workspace
        .tokens()
        .approve(project.id.as_str(), 1, "human-owner")
        .unwrap();
    drop(workspace);

    let reopened = Workspace::open(&db, &migrations_dir()).unwrap();
    let stored = reopened.directions().get(&proposal.id).unwrap();
    assert_eq!(stored.status, DirectionStatus::Approved);
    assert_eq!(stored.approved_by.as_deref(), Some("human-owner"));
    assert_eq!(
        reopened
            .directions()
            .list(project.id.as_str())
            .unwrap()
            .len(),
        1
    );
    let token = reopened.tokens().version(project.id.as_str(), 1).unwrap();
    assert!(token.approved);
    assert_eq!(
        reopened
            .tokens()
            .latest(project.id.as_str())
            .unwrap()
            .version,
        1
    );

    let v2 = TokenSet {
        project_id: project.id.to_string(),
        version: 2,
        tokens: vec![],
        consumers: vec![],
        approved: false,
    };
    reopened.tokens().save_draft(v2).unwrap();
}
