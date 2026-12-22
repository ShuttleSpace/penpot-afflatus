//! Capability-gated gateway: the only place that talks to Penpot.
use crate::bridge::{BridgeError, PenpotBridge};
use crate::capability::{CapabilityError, CapabilityMatrix, CAPABILITY_UNAVAILABLE};
use crate::session::SessionRef;
use crate::snapshot::{Snapshot, SnapshotShape};
use serde_json::Value;

#[derive(Debug)]
pub enum GatewayError {
    Capability(CapabilityError),
    Bridge(BridgeError),
    /// A value that `read_only` inspection is not allowed to produce.
    MutationInInspection(String),
}

impl From<CapabilityError> for GatewayError {
    fn from(e: CapabilityError) -> Self {
        Self::Capability(e)
    }
}
impl From<BridgeError> for GatewayError {
    fn from(e: BridgeError) -> Self {
        Self::Bridge(e)
    }
}

impl std::fmt::Display for GatewayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Capability(e) => write!(f, "{e}"),
            Self::Bridge(e) => write!(f, "{e}"),
            Self::MutationInInspection(d) => write!(f, "inspection attempted a mutation: {d}"),
        }
    }
}
impl std::error::Error for GatewayError {}

impl GatewayError {
    pub fn code(&self) -> &str {
        match self {
            Self::Capability(e) => e.code,
            Self::Bridge(_) => "PENPOT_BRIDGE_ERROR",
            Self::MutationInInspection(_) => "MUTATION_IN_INSPECTION",
        }
    }
}

pub struct Gateway<B: PenpotBridge> {
    bridge: B,
    matrix: CapabilityMatrix,
    session: SessionRef,
    version: String,
}

impl<B: PenpotBridge> Gateway<B> {
    /// Connects, probes the target version and refuses it when the matrix was not verified there.
    pub fn connect(bridge: B, session: SessionRef) -> Result<Self, GatewayError> {
        let version = bridge.version()?;
        let matrix = CapabilityMatrix::verified_2_18();
        matrix.check_version(&version)?;
        Ok(Self {
            bridge,
            matrix,
            session,
            version,
        })
    }

    pub fn session_ref_redacted(&self) -> String {
        self.session.redacted()
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn matrix(&self) -> &CapabilityMatrix {
        &self.matrix
    }

    pub fn bridge(&self) -> &B {
        &self.bridge
    }

    /// Read-only inspection of a page. The JS is a fixed read template: it only calls
    /// `findShapes`/`getPluginData` and can never create, update or remove anything.
    pub fn inspect_page(&self, page_name: Option<&str>) -> Result<Snapshot, GatewayError> {
        const READ_JS: &str = r#"
const out = { page: null, shapes: [] };
const page = penpot.currentPage;
out.page = page.name;
const num = (v) => (typeof v === "number" ? v : null);
const str = (v) => (typeof v === "string" ? v : null);
const safe = (fn, fallback) => { try { return fn(); } catch (_e) { return fallback; } };
for (const s of page.findShapes({})) {
  out.shapes.push({
    node_ref: s.id,
    name: s.name || "",
    shape_type: s.type || "unknown",
    x: s.x || 0, y: s.y || 0,
    width: s.width || 0, height: s.height || 0,
    parent_ref: s.parent && s.parent.id ? s.parent.id : null,
    node_id: s.getPluginData ? (s.getPluginData("diw_node_id") || null) : null,
    text: (s.type === "text" && typeof s.characters === "string") ? s.characters : null,
    fills: safe(() => Array.isArray(s.fills) ? s.fills.map(f => ({
      fillColor: str(f.fillColor), fillOpacity: num(f.fillOpacity), fillType: str(f.fillType)
    })) : [], []),
    strokes: safe(() => Array.isArray(s.strokes) ? s.strokes.map(st => ({
      strokeColor: str(st.strokeColor), strokeOpacity: num(st.strokeOpacity),
      strokeWidth: num(st.strokeWidth), strokeStyle: str(st.strokeStyle),
      strokeAlignment: str(st.strokeAlignment)
    })) : [], []),
    opacity: typeof s.opacity === "number" ? s.opacity : 1,
    effects: safe(() => Array.isArray(s.effects) ? s.effects.map(e => ({
      effectType: str(e.effectType), radius: num(e.radius), offsetX: num(e.offsetX),
      offsetY: num(e.offsetY), spread: num(e.spread), color: str(e.color), opacity: num(e.opacity)
    })) : [], []),
    rotation: typeof s.rotation === "number" ? s.rotation : 0,
    font_family: str(s.fontFamily),
    font_size: num(s.fontSize),
    font_weight: s.fontWeight != null ? String(s.fontWeight) : null,
    radius: typeof s.borderRadius === "number" ? s.borderRadius
      : (Array.isArray(s.borderRadius) ? s.borderRadius.filter(v => typeof v === "number")
      : (typeof s.radius === "number" ? s.radius : null))
  });
}
return out;
"#;
        if has_mutation(READ_JS) {
            return Err(GatewayError::MutationInInspection(READ_JS.into()));
        }
        let mut js = READ_JS.to_string();
        if let Some(name) = page_name {
            // page selection is a navigation, not a content mutation; navigate first, then read.
            // `penpot.openPage` is async: without awaiting it the read below still sees the
            // previous page, so the whole probe runs inside one awaited async body.
            js = format!(
                "return (async () => {{\n\
                 const __pg = penpot.currentFile.pages.find(p => p.name === {});\n\
                 if (!__pg) throw new Error('page not found: ' + {});\n\
                 await penpot.openPage(__pg);\n\
                 {READ_JS}\n\
                 }})();",
                js_string(name),
                js_string(name)
            );
        }
        let reply = self.bridge.execute(&js)?;
        let page = reply
            .result
            .get("page")
            .and_then(|v| v.as_str())
            .unwrap_or(&self.session.file_ref)
            .to_string();
        let mut shapes = Vec::new();
        for item in reply
            .result
            .get("shapes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
        {
            shapes.push(SnapshotShape {
                node_ref: str_field(&item, "node_ref"),
                name: str_field(&item, "name"),
                shape_type: str_field(&item, "shape_type"),
                x: num_field(&item, "x"),
                y: num_field(&item, "y"),
                width: num_field(&item, "width"),
                height: num_field(&item, "height"),
                parent_ref: item
                    .get("parent_ref")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                node_id: item
                    .get("node_id")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                text: item
                    .get("text")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                fills: item
                    .get("fills")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new())),
                strokes: item
                    .get("strokes")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new())),
                opacity: item.get("opacity").and_then(Value::as_f64).unwrap_or(1.0),
                effects: item
                    .get("effects")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new())),
                rotation: item.get("rotation").and_then(Value::as_f64).unwrap_or(0.0),
                font_family: item
                    .get("font_family")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                font_size: item.get("font_size").and_then(Value::as_f64),
                font_weight: item
                    .get("font_weight")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                radius: item.get("radius").cloned().unwrap_or(Value::Null),
            });
        }
        Ok(Snapshot::from_shapes(&self.session.file_ref, &page, shapes))
    }

    /// Runs one already-compiled operation, gated by the capability matrix. This is the single
    /// mutation entry point.
    pub fn apply_operation(
        &self,
        operation: &crate::changeset::Operation,
    ) -> Result<Value, GatewayError> {
        self.matrix
            .authorize_operation(operation.op_type.as_str())?;
        let js = operation.to_js();
        let reply = self.bridge.execute(&js)?;
        Ok(reply.result)
    }

    /// Same as [`apply_operation`], but navigates to `page_name` first so the operation lands on
    /// the intended page of the open file.
    pub fn apply_operation_in_page(
        &self,
        operation: &crate::changeset::Operation,
        page_name: Option<&str>,
    ) -> Result<Value, GatewayError> {
        self.matrix
            .authorize_operation(operation.op_type.as_str())?;
        let nav = match page_name {
            // `penpot.openPage` is async; the operation must run after the navigation settles.
            Some(name) => format!(
                "const __nav = (async () => {{ const __pg = penpot.currentFile.pages.find(p => p.name === {}); \
                 if (!__pg) throw new Error('page not found: ' + {}); await penpot.openPage(__pg); }})();\n",
                js_string(name),
                js_string(name)
            ),
            None => String::new(),
        };
        let js = if page_name.is_some() {
            format!(
                "return (async () => {{ {nav} await __nav; return {}; }})();",
                operation.to_js()
            )
        } else {
            operation.to_js()
        };
        let reply = self.bridge.execute(&js)?;
        Ok(reply.result)
    }
}

/// Anything that would write to the file. Read-only inspection JS must contain none of these.
const MUTATING_VERBS: [&str; 9] = [
    "createBoard",
    "createRectangle",
    "createEllipse",
    "createText",
    "createShape",
    "createPage",
    "appendChild",
    "remove(",
    "setPluginData(",
];

pub fn has_mutation(js: &str) -> bool {
    MUTATING_VERBS.iter().any(|v| js.contains(v))
}

fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string()
}

fn num_field(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(0.0)
}

/// Builds the SessionRef the gateway stores. The credential itself is never part of it; it is
/// fetched from the OS credential store at the moment of a remote call.
pub fn session_ref(
    session_id: &str,
    base_url: &str,
    file_ref: &str,
    project_ref: &str,
    credential_service: &str,
) -> SessionRef {
    SessionRef {
        session_id: session_id.to_string(),
        base_url: base_url.to_string(),
        file_ref: file_ref.to_string(),
        project_ref: project_ref.to_string(),
        credential_service: credential_service.to_string(),
    }
}

/// The error text of an unsupported-version refusal; used in fixtures.
pub fn unavailable_code() -> &'static str {
    CAPABILITY_UNAVAILABLE
}
