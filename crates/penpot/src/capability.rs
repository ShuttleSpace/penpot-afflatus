//! Penpot capability matrix, version gating and the operation allowlist.
//!
//! Only operations whose capability the matrix marks `supported` or `partial` (with a recorded
//! degradation) may reach a Penpot file. Everything else returns `CAPABILITY_UNAVAILABLE`.
use serde::{Deserialize, Serialize};
use std::fmt;

pub const CAPABILITY_UNAVAILABLE: &str = "CAPABILITY_UNAVAILABLE";
/// Penpot versions the matrix was verified against. A patch of the same minor line is accepted;
/// another minor or major line is not.
pub const VERIFIED_MINOR: (u32, u32) = (2, 18);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    Supported,
    Partial,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capability {
    pub name: String,
    pub status: CapabilityStatus,
    pub tool: String,
    pub verified_version: String,
    /// What reads back differently from what was written, for `partial` capabilities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degradation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityError {
    pub code: &'static str,
    pub detail: String,
}

impl fmt::Display for CapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for CapabilityError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityMatrix {
    pub penpot_version: String,
    pub capabilities: Vec<Capability>,
}

/// Operation types the gateway's compiler implements, with the capability each needs.
/// `raw_execute_code` is deliberately absent: the raw plugin bridge is never exposed.
pub const OPERATION_ALLOWLIST: [(&str, &str); 6] = [
    ("create_page", "page"),
    ("create_frame", "shape"),
    ("create_shape", "shape"),
    ("create_text", "text"),
    ("update_node", "shape"),
    ("delete_node", "shape"),
];

pub fn parse_version(line: &str) -> Option<(u32, u32, u32)> {
    let core = line.trim().trim_start_matches('v');
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .map(|p| p.split(|c: char| !c.is_ascii_digit()).next().unwrap_or(""))
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    Some((major, minor, patch))
}

impl CapabilityMatrix {
    /// The matrix recorded by the Phase 0 probe on Penpot 2.18.7 (see
    /// `docs/design-intelligence-workbench/implementation/evidence/phase-0/penpot-capabilities.md`).
    pub fn verified_2_18() -> Self {
        let cap = |name: &str, status, tool: &str, degradation: Option<&str>| Capability {
            name: name.to_string(),
            status,
            tool: tool.to_string(),
            verified_version: "2.18.7".to_string(),
            degradation: degradation.map(str::to_string),
        };
        Self {
            penpot_version: "2.18.7".to_string(),
            capabilities: vec![
                cap("inspect", CapabilityStatus::Supported, "execute_code", None),
                cap("page", CapabilityStatus::Supported, "execute_code", None),
                cap("shape", CapabilityStatus::Supported, "execute_code", None),
                cap(
                    "text",
                    CapabilityStatus::Partial,
                    "execute_code",
                    Some("fontWeight reads back as 400; only registry font families are accepted"),
                ),
                cap(
                    "image",
                    CapabilityStatus::Unsupported,
                    "execute_code",
                    Some("no verified operation compiler for image payloads"),
                ),
                cap(
                    "component",
                    CapabilityStatus::Unsupported,
                    "execute_code",
                    Some("no verified operation compiler for components or instances"),
                ),
                cap(
                    "variables",
                    CapabilityStatus::Unsupported,
                    "execute_code",
                    Some("no verified operation compiler for design token bindings"),
                ),
                cap(
                    "prototype",
                    CapabilityStatus::Unsupported,
                    "execute_code",
                    Some("no verified operation compiler for prototype interactions"),
                ),
                cap("export", CapabilityStatus::Supported, "export_shape", None),
                cap(
                    "history",
                    CapabilityStatus::Unsupported,
                    "execute_code",
                    Some("currentUser/version history need user:read"),
                ),
            ],
        }
    }

    /// Refuses a target whose version the matrix was not verified against.
    pub fn check_version(&self, target_version: &str) -> Result<(u32, u32, u32), CapabilityError> {
        let parsed = parse_version(target_version).ok_or_else(|| CapabilityError {
            code: CAPABILITY_UNAVAILABLE,
            detail: format!("unparsable Penpot version {target_version:?}"),
        })?;
        if (parsed.0, parsed.1) != VERIFIED_MINOR {
            return Err(CapabilityError {
                code: CAPABILITY_UNAVAILABLE,
                detail: format!(
                    "Penpot {target_version} is outside the verified {} line ({})",
                    format!("{}.{}", VERIFIED_MINOR.0, VERIFIED_MINOR.1),
                    self.penpot_version
                ),
            });
        }
        Ok(parsed)
    }

    pub fn status(&self, name: &str) -> Option<&Capability> {
        self.capabilities.iter().find(|c| c.name == name)
    }

    /// Resolves the capability an operation type needs and refuses it when the matrix does not
    /// support it. `partial` capabilities are allowed; the caller records the degradation.
    pub fn authorize_operation(
        &self,
        operation_type: &str,
    ) -> Result<&Capability, CapabilityError> {
        let capability = OPERATION_ALLOWLIST
            .iter()
            .find(|(op, _)| *op == operation_type)
            .map(|(_, cap)| *cap)
            .ok_or_else(|| CapabilityError {
                code: CAPABILITY_UNAVAILABLE,
                detail: format!("operation {operation_type} is not in the gateway allowlist"),
            })?;
        let entry = self.status(capability).ok_or_else(|| CapabilityError {
            code: CAPABILITY_UNAVAILABLE,
            detail: format!("capability {capability} is not in the matrix"),
        })?;
        if entry.status == CapabilityStatus::Unsupported {
            return Err(CapabilityError {
                code: CAPABILITY_UNAVAILABLE,
                detail: format!(
                    "capability {capability} is unsupported on Penpot {}",
                    self.penpot_version
                ),
            });
        }
        Ok(entry)
    }
}
