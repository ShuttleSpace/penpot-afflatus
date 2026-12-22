//! MCP `ServerHandler` implementation. Tool visibility and resource visibility
//! both go through the same Application grant check.
use crate::auth::{authorize_resource, authorize_tool, Caller};
use crate::catalog::{self, Access, ToolSpec, RESOURCE_TEMPLATES};
use crate::executor::{dispatch, ToolExecutor};
use di_application::RightsPort;
use di_application::{AppError, Application};
use di_domain::{AssetId, Operation};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListResourcesResult,
    ListToolsResult, ReadResourceResponse, ReadResourceResult, Resource, ServerCapabilities,
    ServerConfig, Tool, ToolAnnotations,
};
use rmcp::{RoleServer, ServerHandler};
use serde_json::{Map, Value};
use std::sync::Arc;

pub struct McpServer<S: RightsPort + 'static, E: ToolExecutor + 'static> {
    app: Application<S>,
    executor: E,
    caller: Caller,
}

impl<S: RightsPort + 'static, E: ToolExecutor + 'static> McpServer<S, E> {
    pub fn new(app: Application<S>, executor: E, caller: Caller) -> Self {
        Self {
            app,
            executor,
            caller,
        }
    }

    fn visible_tools(&self) -> Vec<ToolSpec> {
        catalog::catalog()
            .into_iter()
            .filter(|spec| authorize_tool(&self.app, &self.caller, spec, spec.capability).is_ok())
            .collect()
    }

    pub fn visible_resources(&self) -> Vec<String> {
        RESOURCE_TEMPLATES
            .iter()
            .filter(|uri| {
                let capability = resource_capability(uri);
                authorize_resource(&self.app, &self.caller, capability, capability).is_ok()
            })
            .map(|s| s.to_string())
            .collect()
    }

    /// Direct, transport-independent call path. Used by the CLI and by tests.
    pub fn call(&self, name: &str, args: Map<String, Value>) -> Result<Value, AppError> {
        if catalog::FORBIDDEN_TOOLS.contains(&name) {
            return Err(AppError::Forbidden("TOOL_FORBIDDEN".into()));
        }
        let spec = catalog::find(name)
            .ok_or_else(|| AppError::NotFound(format!("unknown tool {name}")))?;
        authorize_tool(
            &self.app,
            &self.caller,
            &spec,
            self.resource_for(&spec, &args),
        )?;
        let result = dispatch(&self.executor, &spec, &self.caller, args)?;
        if spec.name == "di_search_design" {
            self.filter_assets_by_policy(result)
        } else {
            Ok(result)
        }
    }

    /// Design search results are filtered through the shared asset rights gate.
    /// A revoked or ungranted source cannot leak through the MCP adapter.
    fn filter_assets_by_policy(&self, mut result: Value) -> Result<Value, AppError> {
        if let Some(assets) = result.get_mut("assets").and_then(Value::as_array_mut) {
            assets.retain(|item| {
                let Some(id) = item.get("asset_id").and_then(Value::as_str) else {
                    return false;
                };
                let Ok(asset_id) = AssetId::parse(id) else {
                    return false;
                };
                self.app
                    .check_asset_access(
                        self.caller.subject_type,
                        &self.caller.subject_id,
                        &asset_id,
                        Operation::Display,
                        None,
                    )
                    .is_ok()
            });
        }
        Ok(result)
    }

    fn resource_for<'a>(&self, spec: &'a ToolSpec, args: &'a Map<String, Value>) -> &'a str {
        for key in [
            "project_id",
            "asset_id",
            "entity_id",
            "changeset_id",
            "review_issue_id",
            "workflow_id",
            "run_id",
        ] {
            if let Some(value) = args.get(key).and_then(Value::as_str) {
                return value;
            }
        }
        spec.capability
    }

    /// Sync resource read path shared by the MCP handler and tests. The concrete URI is
    /// matched against the capability-filtered templates before the host facade is called.
    pub fn read_resource(&self, uri: &str) -> Result<Value, AppError> {
        if !self
            .visible_resources()
            .iter()
            .any(|template| resource_matches_template(template, uri))
        {
            return Err(AppError::Forbidden("RESOURCE_FORBIDDEN".into()));
        }
        let capability = resource_capability(uri);
        let use_case = match capability {
            "brief" => "brief.get",
            "research" => "research.get",
            "asset" => "asset.get_metadata",
            _ => "handoff.get_manifest",
        };
        self.executor.execute(
            use_case,
            &self.caller,
            serde_json::json!({"resource_uri": uri, "capability": capability}),
        )
    }
}

fn resource_matches_template(template: &str, uri: &str) -> bool {
    let template_segments: Vec<&str> = template.split('/').collect();
    let uri_segments: Vec<&str> = uri.split('/').collect();
    template_segments.len() == uri_segments.len()
        && template_segments
            .iter()
            .zip(&uri_segments)
            .all(|(t, u)| (t.starts_with('{') && t.ends_with('}') && !u.is_empty()) || t == u)
}

fn resource_capability(uri: &str) -> &'static str {
    if uri.contains("brief") {
        "brief"
    } else if uri.contains("research") {
        "research"
    } else if uri.contains("assets") {
        "asset"
    } else {
        "handoff"
    }
}

impl<S: RightsPort + 'static, E: ToolExecutor + 'static> ServerHandler for McpServer<S, E> {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
    }

    async fn list_tools(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: rmcp::service::RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        let tools = self
            .visible_tools()
            .into_iter()
            .map(|spec| {
                let mut tool = Tool::new(spec.name, spec.description, Arc::new(spec.input_schema));
                let mut annotations = ToolAnnotations::default();
                annotations.read_only_hint = Some(spec.access == Access::Read);
                tool.annotations = Some(annotations);
                tool
            })
            .collect();
        let mut result = ListToolsResult::default();
        result.tools = tools;
        Ok(result)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: rmcp::service::RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        let args = request.arguments.unwrap_or_default();
        match self.call(&request.name, args) {
            Ok(value) => {
                let text =
                    serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
                Ok(CallToolResponse::Complete(CallToolResult::success(vec![
                    ContentBlock::Text(rmcp::model::TextContent::new(text)),
                ])))
            }
            Err(err) => Ok(CallToolResponse::Complete(CallToolResult::error(vec![
                ContentBlock::Text(rmcp::model::TextContent::new(format!(
                    "{}: {}",
                    err.code(),
                    err
                ))),
            ]))),
        }
    }

    async fn list_resources(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: rmcp::service::RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, rmcp::ErrorData> {
        let resources = self
            .visible_resources()
            .into_iter()
            .map(|uri| Resource::new(uri.clone(), uri))
            .collect();
        let mut result = ListResourcesResult::default();
        result.resources = resources;
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: rmcp::model::ReadResourceRequestParams,
        _context: rmcp::service::RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, rmcp::ErrorData> {
        let uri = request.uri.to_string();
        let payload = self
            .read_resource(&uri)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ReadResourceResponse::Complete(ReadResourceResult::new(
            vec![rmcp::model::ResourceContents::TextResourceContents {
                uri,
                mime_type: Some("application/json".into()),
                text: payload.to_string(),
                meta: None,
            }],
        )))
    }
}
