export interface Health {
  status: string
  penpot_configured: boolean
  handoff_configured: boolean
  tools: number
}

export interface Project {
  id: string
  name: string
  status: string
  version: number
  created_at: string
  updated_at: string
  archived_at?: string | null
}

export interface Brief {
  project_id: string
  facts: string[]
  assumptions: string[]
  unknowns: string[]
  version: number
  updated_by: string
  updated_at: string
}

export interface ReviewIssue {
  id: string
  project_id?: string
  title: string
  original_feedback: string
  original_text?: string
  acceptance_criteria: string[] | null
  status: string
  created_at: string
  updated_at?: string
}

export interface HandoffSummary {
  version: number
  relative_path: string
  artifact_count: number
  created_at: string
}

export interface Bundle {
  project: Project
  brief: Brief | null
  reviews: ReviewIssue[]
  handoffs: HandoffSummary[]
}

export interface EvidenceItem {
  id: string
  claim: string
  source_type: string
  source_ref: string
  source_url?: string | null
  captured_at: string
  verification_status: string
  confidence: number
  policy_snapshot_id?: string | null
  policy_invalidated_at?: string | null
  created_at: string
}

export interface AnalysisTask {
  id: string
  project_id: string
  entity_id: string
  entity_kind: string
  asset_id?: string | null
  capability: string
  status: string
  attempts: number
  max_attempts: number
  idempotency_key: string
  input_ref: string
  source_ref: string
  policy_snapshot_id: string
  metadata?: unknown
  error?: string | null
  created_at: string
  updated_at: string
}

export interface Observation {
  id: string
  entity_id: string
  entity_kind: string
  provider: string
  model: string
  source_ref: string
  payload: unknown
  confidence: number
  status: string
  version: number
  created_at: string
  updated_at: string
}

export interface Decision {
  id: string
  project_id: string
  title: string
  decision: string
  rationale: string
  status: string
  version: number
  created_at: string
}

export interface Activity {
  tasks: AnalysisTask[]
  observations: Observation[]
  decisions: Decision[]
}

export interface LibraryRecord {
  entity_type: string
  entity_id: string
  title: string
  body: string
  tags: string[]
  provenance: unknown
  rights_state: string
  can_index_text?: number | boolean
  confidence: number
  policy_snapshot_id?: string | null
  updated_at: string
}

export interface LibraryPage {
  items: LibraryRecord[]
  next_cursor: string | null
}

export interface LibraryDetail {
  record: LibraryRecord
  provenance: unknown
  rights_state: string
  confidence: number
}

export interface PenpotSession {
  session_ref: string
  file_ref: string
  available: boolean
}

export interface PenpotCapability {
  name: string
  status: string
  tool: string
  verified_version: string
  degradation?: string | null
}

export interface ToolInfo {
  name: string
  description: string
  use_case: string
  capability: string
  access: string
}


export interface CompetitorScreenResult {
  screen_id: string
  app_id: string
  asset_id: string
  title: string
  filename: string
  mime: string
  size_bytes: number
  width: number
  height: number
  sha256: string
  palette: string[]
  orientation: string
  layout_summary: string
  tags: string[]
  library_entity_type: string
  library_entity_id: string
}

export interface CompetitorExtractionResult {
  project_id: string
  app: {
    id: string
    name: string
    entity_type: string
    library_entity_id: string
    reference_version: number
  }
  source_id: string
  policy_snapshot_id: string
  extracted_count: number
  screens: CompetitorScreenResult[]
  screen_entity_ids: string[]
  rights_basis: string
}


export interface RequirementAnalysis {
  facts: string[]
  assumptions: string[]
  unknowns: string[]
  model: string
  prompt_version: string
}

export interface PenpotSettings {
  configured: boolean
  sessionId: string
  baseUrl: string
  fileRef: string
  projectRef: string
  bridgeArgv: string[]
  pageName: string
  timeoutMs: number
  updatedAt?: string | null
  hasEnvOverride?: boolean
}

export interface PenpotDetectResult {
  found: boolean
  base_url: string
  version?: string | null
  checked: string[]
}
