//! Phase 4 project design system: tokens, aliases, platform variants and impact diffs.
use crate::DomainError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    Color,
    Typography,
    Spacing,
    Radius,
    Shadow,
    Opacity,
    Border,
    Other,
}

impl TokenType {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "color" => Self::Color,
            "typography" => Self::Typography,
            "spacing" => Self::Spacing,
            "radius" => Self::Radius,
            "shadow" => Self::Shadow,
            "opacity" => Self::Opacity,
            "border" => Self::Border,
            "other" => Self::Other,
            _ => return Err(DomainError::InvalidValue(format!("token type: {value}"))),
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Typography => "typography",
            Self::Spacing => "spacing",
            Self::Radius => "radius",
            Self::Shadow => "shadow",
            Self::Opacity => "opacity",
            Self::Border => "border",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenStatus {
    Draft,
    Proposed,
    Approved,
    Deprecated,
}

impl TokenStatus {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "draft" => Self::Draft,
            "proposed" => Self::Proposed,
            "approved" => Self::Approved,
            "deprecated" => Self::Deprecated,
            _ => return Err(DomainError::InvalidValue(format!("token status: {value}"))),
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Proposed => "proposed",
            Self::Approved => "approved",
            Self::Deprecated => "deprecated",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenValue {
    Color(String),
    Number(f64),
    Typography {
        font_family: String,
        font_size: f64,
        font_weight: Option<u32>,
        line_height: Option<f64>,
    },
    Json(Value),
}

impl TokenValue {
    pub fn color(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        let ok = value.starts_with('#')
            || value.starts_with("rgb(")
            || value.starts_with("rgba(")
            || value.starts_with("hsl(")
            || value.starts_with("hsla(");
        if !ok || value.trim() != value {
            return Err(DomainError::InvalidValue(format!("invalid color: {value}")));
        }
        Ok(Self::Color(value))
    }
    pub fn number(value: f64) -> Result<Self, DomainError> {
        if !value.is_finite() {
            return Err(DomainError::InvalidValue(
                "token number must be finite".into(),
            ));
        }
        Ok(Self::Number(value))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PlatformVariant {
    pub platform: String,
    pub value: TokenValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DesignToken {
    pub token_id: String,
    pub name: String,
    pub token_type: TokenType,
    pub value: TokenValue,
    pub alias_ref: Option<String>,
    pub status: TokenStatus,
    pub platform_variants: Vec<PlatformVariant>,
}

impl DesignToken {
    pub fn new(
        token_id: impl Into<String>,
        name: impl Into<String>,
        token_type: TokenType,
        value: TokenValue,
        status: TokenStatus,
    ) -> Result<Self, DomainError> {
        let token = Self {
            token_id: token_id.into(),
            name: name.into(),
            token_type,
            value,
            alias_ref: None,
            status,
            platform_variants: Vec::new(),
        };
        token.validate_shape()?;
        Ok(token)
    }

    pub fn validate_shape(&self) -> Result<(), DomainError> {
        validate_token_id(&self.token_id)?;
        if self.name.trim().is_empty() || self.name.trim() != self.name {
            return Err(DomainError::InvalidValue(
                "token name must be trimmed".into(),
            ));
        }
        validate_token_value(self.token_type, &self.value)?;
        let mut platforms = HashSet::new();
        for variant in &self.platform_variants {
            if variant.platform.trim().is_empty() || variant.platform.trim() != variant.platform {
                return Err(DomainError::InvalidValue(
                    "platform variant must name a platform explicitly".into(),
                ));
            }
            if !platforms.insert(variant.platform.clone()) {
                return Err(DomainError::InvalidValue(format!(
                    "duplicate platform variant: {}",
                    variant.platform
                )));
            }
            validate_token_value(self.token_type, &variant.value)?;
        }
        Ok(())
    }

    /// Platform variants are explicit: once a token declares variants it does not silently copy
    /// another platform's value to an undeclared platform.
    pub fn resolve_for_platform(&self, platform: &str) -> Result<&TokenValue, DomainError> {
        if self.platform_variants.is_empty() {
            return Ok(&self.value);
        }
        self.platform_variants
            .iter()
            .find(|variant| variant.platform == platform)
            .map(|variant| &variant.value)
            .ok_or_else(|| {
                DomainError::InvalidValue(format!(
                    "token {} has no explicit variant for platform {platform}",
                    self.token_id
                ))
            })
    }
}

pub fn validate_token_id(value: &str) -> Result<(), DomainError> {
    let len = value.len();
    if !(1..=128).contains(&len) {
        return Err(DomainError::InvalidId(value.to_string()));
    }
    let mut bytes = value.bytes();
    match bytes.next() {
        Some(b) if b.is_ascii_alphanumeric() => {}
        _ => return Err(DomainError::InvalidId(value.to_string())),
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-')) {
        return Err(DomainError::InvalidId(value.to_string()));
    }
    Ok(())
}

pub fn validate_token_value(token_type: TokenType, value: &TokenValue) -> Result<(), DomainError> {
    match (token_type, value) {
        (TokenType::Color, TokenValue::Color(color)) => {
            TokenValue::color(color.clone())?;
            Ok(())
        }
        (TokenType::Color, _) => Err(DomainError::InvalidValue(
            "color token requires a color value".into(),
        )),
        (TokenType::Spacing, TokenValue::Number(n))
        | (TokenType::Radius, TokenValue::Number(n)) => {
            if !n.is_finite() || *n < 0.0 {
                return Err(DomainError::InvalidValue(
                    "spacing/radius token must be finite and non-negative".into(),
                ));
            }
            Ok(())
        }
        (TokenType::Spacing, _) | (TokenType::Radius, _) => Err(DomainError::InvalidValue(
            "spacing/radius token requires a number".into(),
        )),
        (TokenType::Opacity, TokenValue::Number(n)) => {
            if !n.is_finite() || !(0.0..=1.0).contains(n) {
                return Err(DomainError::InvalidValue(
                    "opacity token must be in 0..=1".into(),
                ));
            }
            Ok(())
        }
        (
            TokenType::Typography,
            TokenValue::Typography {
                font_family,
                font_size,
                ..
            },
        ) => {
            if font_family.trim().is_empty() || !font_size.is_finite() || *font_size <= 0.0 {
                return Err(DomainError::InvalidValue(
                    "typography token requires family and positive size".into(),
                ));
            }
            Ok(())
        }
        (TokenType::Shadow, TokenValue::Json(v)) if v.is_object() || v.is_array() => Ok(()),
        (TokenType::Border, TokenValue::Json(v))
            if v.is_object() || v.is_string() || v.is_number() =>
        {
            Ok(())
        }
        (TokenType::Other, _) => Ok(()),
        _ => Err(DomainError::InvalidValue(format!(
            "token value does not match type {}",
            token_type.as_str()
        ))),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TokenConsumer {
    pub consumer_id: String,
    pub token_id: String,
    pub expected_type: TokenType,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TokenSet {
    pub project_id: String,
    pub version: u32,
    pub tokens: Vec<DesignToken>,
    pub consumers: Vec<TokenConsumer>,
    #[serde(default)]
    pub approved: bool,
}

impl TokenSet {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.project_id.trim().is_empty() || self.version == 0 {
            return Err(DomainError::InvalidValue(
                "token set requires project and positive version".into(),
            ));
        }
        let mut by_id: HashMap<&str, &DesignToken> = HashMap::new();
        let mut names = HashSet::new();
        for token in &self.tokens {
            token.validate_shape()?;
            if by_id.insert(token.token_id.as_str(), token).is_some() {
                return Err(DomainError::InvalidValue(format!(
                    "duplicate token id: {}",
                    token.token_id
                )));
            }
            if !names.insert(token.name.as_str()) {
                return Err(DomainError::InvalidValue(format!(
                    "duplicate token name: {}",
                    token.name
                )));
            }
        }
        for token in &self.tokens {
            if let Some(alias) = &token.alias_ref {
                let target = by_id
                    .get(alias.as_str())
                    .ok_or_else(|| DomainError::InvalidValue(format!("unknown alias: {alias}")))?;
                if target.token_type != token.token_type {
                    return Err(DomainError::InvalidValue(format!(
                        "alias {} type mismatch: {} vs {}",
                        token.token_id,
                        token.token_type.as_str(),
                        target.token_type.as_str()
                    )));
                }
            }
        }
        // Cycle detection over alias edges.
        let aliases: BTreeMap<&str, &str> = self
            .tokens
            .iter()
            .filter_map(|t| t.alias_ref.as_deref().map(|a| (t.token_id.as_str(), a)))
            .collect();
        for token in &self.tokens {
            let mut seen = HashSet::new();
            let mut cursor = token.token_id.as_str();
            while let Some(next) = aliases.get(cursor) {
                if !seen.insert(cursor) || *next == token.token_id.as_str() {
                    return Err(DomainError::Cycle);
                }
                cursor = next;
            }
        }
        let mut consumer_ids = HashSet::new();
        for consumer in &self.consumers {
            if consumer.consumer_id.trim().is_empty()
                || !consumer_ids.insert(consumer.consumer_id.as_str())
            {
                return Err(DomainError::InvalidValue(
                    "consumer id must be unique and non-empty".into(),
                ));
            }
            let token = by_id.get(consumer.token_id.as_str()).ok_or_else(|| {
                DomainError::InvalidValue(format!("unknown consumer token: {}", consumer.token_id))
            })?;
            if token.token_type != consumer.expected_type {
                return Err(DomainError::InvalidValue(format!(
                    "consumer {} expects {} but token {} is {}",
                    consumer.consumer_id,
                    consumer.expected_type.as_str(),
                    consumer.token_id,
                    token.token_type.as_str()
                )));
            }
        }
        Ok(())
    }

    pub fn validate_consumer(&self, consumer: &TokenConsumer) -> Result<(), DomainError> {
        let set = TokenSet {
            project_id: self.project_id.clone(),
            version: self.version,
            tokens: self.tokens.clone(),
            consumers: vec![consumer.clone()],
            approved: self.approved,
        };
        set.validate()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenChangeKind {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TokenChange {
    pub token_id: String,
    pub kind: TokenChangeKind,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TokenDiff {
    pub changes: Vec<TokenChange>,
    pub impacted_consumers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TokenSetUpdate {
    pub diff: TokenDiff,
}

pub fn diff_token_sets(old: &TokenSet, new: &TokenSet) -> TokenDiff {
    let old_map: HashMap<&str, &DesignToken> = old
        .tokens
        .iter()
        .map(|t| (t.token_id.as_str(), t))
        .collect();
    let new_map: HashMap<&str, &DesignToken> = new
        .tokens
        .iter()
        .map(|t| (t.token_id.as_str(), t))
        .collect();
    let mut ids: Vec<&str> = old_map.keys().chain(new_map.keys()).copied().collect();
    ids.sort_unstable();
    ids.dedup();
    let mut changes = Vec::new();
    let mut changed_ids = HashSet::new();
    for id in ids {
        match (old_map.get(id), new_map.get(id)) {
            (None, Some(_)) => {
                changes.push(TokenChange {
                    token_id: id.to_string(),
                    kind: TokenChangeKind::Added,
                    fields: Vec::new(),
                });
                // A new token impacts every consumer that references it.
                changed_ids.insert(id.to_string());
            }
            (Some(_), None) => {
                changes.push(TokenChange {
                    token_id: id.to_string(),
                    kind: TokenChangeKind::Removed,
                    fields: Vec::new(),
                });
                changed_ids.insert(id.to_string());
            }
            (Some(a), Some(b)) if a != b => {
                let mut fields = Vec::new();
                if a.name != b.name {
                    fields.push("name".into());
                }
                if a.token_type != b.token_type {
                    fields.push("type".into());
                }
                if a.value != b.value {
                    fields.push("value".into());
                }
                if a.alias_ref != b.alias_ref {
                    fields.push("alias_ref".into());
                }
                if a.status != b.status {
                    fields.push("status".into());
                }
                if a.platform_variants != b.platform_variants {
                    fields.push("platform_variants".into());
                }
                changes.push(TokenChange {
                    token_id: id.to_string(),
                    kind: TokenChangeKind::Changed,
                    fields,
                });
                changed_ids.insert(id.to_string());
            }
            _ => {}
        }
    }
    // Alias dependents are impacted when their target changes.
    let mut impacted_ids = changed_ids.clone();
    for token in new.tokens.iter().chain(old.tokens.iter()) {
        if let Some(alias) = &token.alias_ref {
            if impacted_ids.contains(alias) {
                impacted_ids.insert(token.token_id.clone());
            }
        }
    }
    let mut impacted_consumers: Vec<String> = old
        .consumers
        .iter()
        .chain(new.consumers.iter())
        .filter(|consumer| impacted_ids.contains(&consumer.token_id))
        .map(|consumer| consumer.consumer_id.clone())
        .collect();
    impacted_consumers.sort();
    impacted_consumers.dedup();
    TokenDiff {
        changes,
        impacted_consumers,
    }
}
