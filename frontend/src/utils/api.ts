import type { StructuralAnalysis } from './model-families';
import type { Hypotheses, Hypothesis } from './hypotheses';
import { invoke } from '@tauri-apps/api/core';
import { DEFAULT_DECIMAL_DIGITS, normalizeDecimalDigits } from './number-format';

// StatSEM runs only inside the Tauri desktop shell. The shell launches the
// Rust engine on a random loopback port with a per-launch secret token; both
// are held in memory here and never persisted, logged or exported.
let API_BASE = '';
let SESSION_TOKEN = '';

export async function initializeBackend(): Promise<void> {
  const session = await invoke<{ url: string; token: string }>('backend_session');
  API_BASE = session.url;
  SESSION_TOKEN = session.token;
}

export function backendUrl(): string {
  return API_BASE;
}

const nativeFetch = window.fetch.bind(window);

/** Fetch against the local engine with the session token attached. */
export async function apiFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
  if (!SESSION_TOKEN) throw new Error('The StatSEM engine is not connected.');
  const headers = new Headers(init?.headers || {});
  headers.set('Authorization', `Bearer ${SESSION_TOKEN}`);
  // The engine answers 503 when its connection limit is reached; retry briefly.
  for (let attempt = 0; ; attempt++) {
    const response = await nativeFetch(input, { ...init, headers });
    // The engine refuses analyses without an active subscription: re-check so
    // the renew screen appears (and a just-renewed plan is picked up).
    if (response.status === 402) void import('./subscription').then(({ refreshSubscription }) => refreshSubscription());
    if (response.status !== 503 || attempt >= 4) return response;
    await new Promise(resolve => setTimeout(resolve, 250 * 2 ** attempt));
  }
}

const fetch = apiFetch;

export interface WorkspaceMetadata {
  name: string;
  created_at: string;
  modified_at: string;
  projects: Array<{ path: string; name: string }>;
  archived_projects?: Array<{ path: string; name: string; archived_at?: string }>;
}

export interface WorkspaceResponse {
  status?: string;
  path?: string;
  workspace?: WorkspaceMetadata;
  error?: string;
}

export interface RecentWorkspace {
  path: string;
  name: string;
  modified_at: string;
  workspace_count: number;
}

export interface ProjectResponse {
  status?: string;
  project_path?: string;
  project_name?: string;
  workspace?: WorkspaceMetadata;
  error?: string;
}

export interface ConstructSpec {
  id: string;
  name: string;
  type: 'reflective' | 'formative';
  indicators: string[];
}

export interface IndicatorSpec {
  id: string;
  column: string;
}

export interface PathSpec {
  from: string;
  to: string;
}

export interface ModelSpec {
  constructs: ConstructSpec[];
  indicators: IndicatorSpec[];
  paths: PathSpec[];
  dataset_id?: string;
  [key: string]: any;
}

export interface ValidationResponse {
  is_valid: boolean;
  errors: string[];
  warnings: string[];
  exogenous_constructs: string[];
  endogenous_constructs: string[];
  isolated_constructs: string[];
  error?: string;
}

export interface SaveModelResponse {
  status?: string;
  validation?: ValidationResponse;
  error?: string;
}

export interface LoadModelResponse {
  spec?: ModelSpec | null;
  diagram_layout?: any | null;
  updated_at?: string | null;
  error?: string;
}

export const api = {
  planPower: async (body: Record<string, unknown>) => {
    const response = await fetch(`${API_BASE}/power/plan`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const result = await response.json();
    if (!response.ok || result.error) throw new Error(result.error || 'Could not calculate sample size');
    return result;
  },
  listDatasetStatistics: async (projectPath: string, datasetId: string) => {
    const response = await fetch(`${API_BASE}/project/dataset-statistics?path=${encodeURIComponent(projectPath)}&dataset_id=${encodeURIComponent(datasetId)}`);
    const result = await response.json();
    if (!response.ok || result.error) throw new Error(result.error || 'Could not load saved statistics');
    return result.results as Array<{ id: string; data: any; created_at: string }>;
  },
  datasetStatistics: async (body: Record<string, unknown>) => {
    const response = await fetch(`${API_BASE}/dataset/statistics`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const result = await response.json();
    if (!response.ok || result.error) throw new Error(result.error || 'Could not calculate statistics');
    return result;
  },
  async openExternalUrl(url: string): Promise<void> {
    if (!/^(?:https?:\/\/|mailto:)/i.test(url) || /[\u0000-\u001f\u007f]/.test(url)) return;
    // Always the system browser; never navigate the app webview to an external page.
    await invoke('open_url', { url });
  },

  async getHealth(): Promise<{ status?: string; backend?: string; home_dir?: string | null } | null> {
    try {
      const res = await fetch(`${API_BASE}/health`);
      if (!res.ok) return null;
      return await res.json();
    } catch {
      return null;
    }
  },

  async createWorkspace(folderPath: string, name: string): Promise<WorkspaceResponse> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/create?folder_path=${encodeURIComponent(folderPath)}&name=${encodeURIComponent(name)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to connect to backend server' };
    }
  },

  async openWorkspace(folderPath: string): Promise<WorkspaceResponse> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/open?folder_path=${encodeURIComponent(folderPath)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to connect to backend server' };
    }
  },

  async getRecentWorkspaces(): Promise<RecentWorkspace[]> {
    try {
      const res = await fetch(`${API_BASE}/workspace/recent`);
      return await res.json();
    } catch {
      return [];
    }
  },

  async deleteWorkspace(folderPath: string): Promise<{ status?: string; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/delete?folder_path=${encodeURIComponent(folderPath)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to delete workspace' };
    }
  },

  async addProject(folderPath: string, projectName: string): Promise<ProjectResponse> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/add-project?folder_path=${encodeURIComponent(folderPath)}&project_name=${encodeURIComponent(projectName)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to connect to backend server' };
    }
  },

  async removeProject(folderPath: string, projectFilename: string): Promise<{ status?: string; workspace?: WorkspaceMetadata; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/remove-project?folder_path=${encodeURIComponent(folderPath)}&project_filename=${encodeURIComponent(projectFilename)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to remove project from workspace' };
    }
  },

  async deleteProject(folderPath: string, projectFilename: string): Promise<{ status?: string; workspace?: WorkspaceMetadata; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/delete-project?folder_path=${encodeURIComponent(folderPath)}&project_filename=${encodeURIComponent(projectFilename)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to delete project' };
    }
  },

  async archiveProject(folderPath: string, projectFilename: string): Promise<{ status?: string; workspace?: WorkspaceMetadata; new_path?: string; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/archive-project?folder_path=${encodeURIComponent(folderPath)}&project_filename=${encodeURIComponent(projectFilename)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to archive project' };
    }
  },

  async restoreProject(folderPath: string, projectFilename: string): Promise<{ status?: string; workspace?: WorkspaceMetadata; new_path?: string; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/restore-project?folder_path=${encodeURIComponent(folderPath)}&project_filename=${encodeURIComponent(projectFilename)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to restore project' };
    }
  },

  async deleteArchivedProject(folderPath: string, projectFilename: string): Promise<{ status?: string; workspace?: WorkspaceMetadata; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/delete-archived-project?folder_path=${encodeURIComponent(folderPath)}&project_filename=${encodeURIComponent(projectFilename)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to delete archived project' };
    }
  },

  async archiveWorkspace(folderPath: string): Promise<{ status?: string; old_path?: string; new_path?: string; name?: string; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/archive?folder_path=${encodeURIComponent(folderPath)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to archive workspace' };
    }
  },

  async restoreWorkspace(folderPath: string): Promise<{ status?: string; old_path?: string; new_path?: string; name?: string; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/workspace/restore?folder_path=${encodeURIComponent(folderPath)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to restore workspace' };
    }
  },

  async listArchivedWorkspaces(): Promise<{ status?: string; workspaces: Array<{ id: string; path: string; name: string; original_path?: string; archived_at?: string; project_count?: number }>; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/workspace/archived-list`);
      return await res.json();
    } catch (err: any) {
      return { workspaces: [], error: err?.message || 'Failed to list archived workspaces' };
    }
  },

  async openProject(path: string): Promise<{ status?: string; path?: string; error?: string }> {
    try {
      const res = await fetch(
        `${API_BASE}/project/open?path=${encodeURIComponent(path)}`,
        { method: 'POST' }
      );
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to open project' };
    }
  },

  async getRecentProjects(): Promise<Array<{ path: string; name: string; modified_at: string }>> {
    try {
      const res = await fetch(`${API_BASE}/project/recent`);
      return await res.json();
    } catch {
      return [];
    }
  },

  async saveProjectData(
    path: string,
    file: File,
    missingValue?: string,
    treatment?: string
  ): Promise<{ status?: string; row_count?: number; dataset_name?: string; error?: string }> {
    try {
      const formData = new FormData();
      formData.append('file', file);
      let url = `${API_BASE}/project/save-data?path=${encodeURIComponent(path)}`;
      if (missingValue) url += `&missing_value=${encodeURIComponent(missingValue)}`;
      if (treatment && treatment !== 'none') url += `&treatment=${encodeURIComponent(treatment)}`;

      const res = await fetch(url, {
        method: 'POST',
        body: formData,
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to save project data' };
    }
  },

  async saveProjectDataJson(
    path: string,
    datasetName: string,
    columns: string[],
    rows: any[][],
    missingValue?: string,
    treatment?: string,
    datasetId?: string,
    dataGroups?: any[]
  ): Promise<{ status?: string; row_count?: number; dataset_name?: string; dataset_id?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/save-data-json`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          path,
          dataset_id: datasetId,
          dataset_name: datasetName,
          columns,
          rows,
          missing_value: missingValue,
          treatment: treatment && treatment !== 'none' ? treatment : undefined,
          data_groups: dataGroups,
        })
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to save project data' };
    }
  },

  async renameProjectDataset(path: string, datasetId: string, name: string): Promise<{ status?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/rename-data`, {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path, dataset_id: datasetId, name }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to rename dataset' };
    }
  },

  async treatMissing(
    path: string,
    method: 'listwise' | 'mean',
    missingValue?: string
  ): Promise<{ status?: string; method?: string; original_row_count?: number; cleaned_row_count?: number; rows_dropped?: number; error?: string }> {
    try {
      let url = `${API_BASE}/project/treat-missing?path=${encodeURIComponent(path)}&method=${method}`;
      if (missingValue) url += `&missing_value=${encodeURIComponent(missingValue)}`;
      const res = await fetch(url, { method: 'POST' });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to treat missing values' };
    }
  },

  async listProjectDatasets(path: string): Promise<{ datasets?: Array<{ id: string; name: string; n_rows: number; n_cols: number; hash: string }>; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/datasets?path=${encodeURIComponent(path)}`);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to list project datasets' };
    }
  },

  async loadProjectData(path: string, datasetId?: string): Promise<{ id?: string; columns?: string[]; rows?: any[][]; dataset_name?: string; dataGroups?: any[]; data_groups?: any[]; error?: string }> {
    try {
      const query = datasetId ? `&dataset_id=${encodeURIComponent(datasetId)}` : '';
      const res = await fetch(`${API_BASE}/project/load-data?path=${encodeURIComponent(path)}${query}`);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load project data' };
    }
  },

  async deleteProjectData(path: string, datasetId?: string): Promise<{ status?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/delete-data`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path, dataset_id: datasetId })
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to delete project data' };
    }
  },

  async validateModel(
    spec: ModelSpec,
    projectPath?: string,
    datasetColumns?: string[]
  ): Promise<ValidationResponse> {
    try {
      const res = await fetch(`${API_BASE}/model/validate`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          spec,
          project_path: projectPath,
          dataset_columns: datasetColumns,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return {
        is_valid: false,
        errors: [err?.message || 'Failed to connect to backend server'],
        warnings: [],
        exogenous_constructs: [],
        endogenous_constructs: [],
        isolated_constructs: [],
        error: err?.message,
      };
    }
  },

  async saveProjectModel(
    projectPath: string,
    spec: ModelSpec,
    diagramLayout?: any,
    modelId?: string
  ): Promise<SaveModelResponse> {
    try {
      const res = await fetch(`${API_BASE}/project/save-model`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          spec,
          diagram_layout: diagramLayout,
          model_id: modelId,
        }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) {
        const errorMsg = data?.error || data?.detail?.[0]?.msg || (typeof data?.detail === 'string' ? data.detail : null) || `Server error (${res.status})`;
        return { error: errorMsg };
      }
      return data;
    } catch (err: any) {
      return { error: err?.message || `Cannot connect to backend server at ${API_BASE}` };
    }
  },

  async loadProjectModel(projectPath: string, modelId?: string): Promise<LoadModelResponse> {
    try {
      const url = modelId
        ? `${API_BASE}/project/load-model?path=${encodeURIComponent(projectPath)}&model_id=${encodeURIComponent(modelId)}`
        : `${API_BASE}/project/load-model?path=${encodeURIComponent(projectPath)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load model' };
    }
  },

  async duplicateModel(projectPath: string, sourceModelId: string, newModelId: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/duplicate-model`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          source_model_id: sourceModelId,
          new_model_id: newModelId,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to duplicate model' };
    }
  },

  async duplicateProject(folderPath: string, sourcePath: string, newName: string, modelIdMap?: Record<string, string>): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/duplicate`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          folder_path: folderPath,
          source_path: sourcePath,
          new_name: newName,
          model_id_map: modelIdMap,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to duplicate study' };
    }
  },

  async moveProject(sourceWorkspacePath: string, targetWorkspacePath: string, sourcePath: string, projectName?: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/move`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          source_workspace_path: sourceWorkspacePath,
          target_workspace_path: targetWorkspacePath,
          source_path: sourcePath,
          project_name: projectName,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to move study' };
    }
  },

  async remapModelIds(projectPath: string, modelIdMap: Record<string, string>): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/remap-model-ids`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          model_id_map: modelIdMap,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to remap model ids' };
    }
  },

  async duplicateWorkspace(sourceFolderPath: string, newName: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/workspace/duplicate`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          source_folder_path: sourceFolderPath,
          new_name: newName,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to duplicate workspace' };
    }
  },

  async runPlsModel(
    projectPath: string,
    spec?: ModelSpec,
    options?: {
      scheme?: string;
      consistent?: boolean;
      settings?: { inner_weighting?: string; missing_treatment?: string; max_iter?: number; tolerance?: number; initial_weights?: 'equal' | 'individual'; individual_initial_weights?: Record<string, number> | null; weight_column?: string | null; data_filter?: { column: string; value: string | number | boolean } | null };
      max_iter?: number;
      tol?: number;
      bootstrap?: boolean;
      n_boot?: number;
      columns?: string[];
      rows?: any[][];
      dataset_name?: string;
      model_id?: string;
      diagram_layout?: any;
    }
  ): Promise<{ status?: string; algorithm?: string; results?: any; validation?: ValidationResponse; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/run-pls`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          spec: spec || undefined,
          scheme: options?.scheme || options?.settings?.inner_weighting || 'path',
          consistent: options?.consistent ?? false,
          settings: options?.settings,
          max_iter: options?.max_iter || options?.settings?.max_iter || 300,
          tol: options?.tol || options?.settings?.tolerance || 1e-7,
          bootstrap: options?.bootstrap || false,
          n_boot: options?.n_boot || 500,
          columns: options?.columns || undefined,
          rows: options?.rows || undefined,
          dataset_name: options?.dataset_name || undefined,
          model_id: options?.model_id || undefined,
          diagram_layout: options?.diagram_layout || undefined,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to execute PLS-SEM calculation' };
    }
  },

  async loadProjectResults(
    projectPath: string,
    algorithm: string = 'pls',
    modelId?: string,
    analysisType?: string,
  ): Promise<{ algorithm?: string; results?: any; created_at?: string; dataset_id?: string | null; spec?: any; diagram_layout?: any; stale?: boolean; error?: string }> {
    try {
      let url = `${API_BASE}/project/load-results?path=${encodeURIComponent(projectPath)}&algorithm=${encodeURIComponent(algorithm)}`;
      if (modelId) {
        url += `&model_id=${encodeURIComponent(modelId)}`;
      }
      if (analysisType) url += `&analysis_type=${encodeURIComponent(analysisType)}`;
      const res = await fetch(url);
      const data = await res.json();
      if (!res.ok) return { error: data?.error || `Failed to load calculation results (${res.status})` };
      // The backend returns JSON null when a calculation does not exist.
      // Callers can then safely check results or an error for every type.
      return data && typeof data === 'object' && !Array.isArray(data) ? data : {};
    } catch (err: any) {
      return { error: err?.message || 'Failed to load calculation results' };
    }
  },

  async saveProjectResults(data: {
    projectPath: string;
    modelId?: string;
    datasetId?: string;
    algorithm?: string;
    analysisType?: string;
    results: any;
    spec?: any;
    diagramLayout?: any;
  }): Promise<{ status?: string; created_at?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/save-results`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          path: data.projectPath,
          model_id: data.modelId,
          dataset_id: data.datasetId,
          algorithm: data.algorithm || 'pls',
          analysis_type: data.analysisType || 'pls',
          results: data.results,
          spec: data.spec,
          diagram_layout: data.diagramLayout,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to save calculation results' };
    }
  },

  async listProjectAnalyses(projectPath: string, modelId?: string): Promise<string[]> {
    try {
      let url = `${API_BASE}/project/analysis-list?path=${encodeURIComponent(projectPath)}`;
      if (modelId) url += `&model_id=${encodeURIComponent(modelId)}`;
      const res = await fetch(url);
      const data = await res.json();
      return Array.isArray(data?.analyses) ? data.analyses : [];
    } catch {
      return [];
    }
  },

  async startBootstrap(
    projectPath: string,
    spec?: ModelSpec,
    options?: {
      n_boot?: number;
      include_raw_samples?: boolean;
      consistent?: boolean;
      seed?: number;
      mode?: 'basic' | 'complete';
      ci_method?: 'percentile' | 'bias_corrected' | 'bca' | 'studentized';
      studentized_resamples?: number;
      significance_level?: number;
      tails?: 'one' | 'two';
      direction?: 'positive' | 'negative';
      parallel?: boolean;
      scheme?: string;
      columns?: string[];
      rows?: any[][];
      dataset_name?: string;
      model_id?: string;
      diagram_layout?: any;
      settings?: any;
    }
  ): Promise<{ status?: string; job_id?: string; n_boot?: number; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/bootstrap-start`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          spec: spec || undefined,
          n_boot: options?.n_boot || 500,
          include_raw_samples: options?.include_raw_samples ?? false,
          include_histograms: true,
          consistent: options?.consistent ?? false,
          seed: options?.seed !== undefined ? options.seed : 42,
          mode: options?.mode,
          ci_method: options?.ci_method,
          studentized_resamples: options?.studentized_resamples,
          significance_level: options?.significance_level,
          tails: options?.tails,
          direction: options?.direction,
          parallel: options?.parallel,
          scheme: options?.scheme || 'path',
          columns: options?.columns || undefined,
          rows: options?.rows || undefined,
          dataset_name: options?.dataset_name || undefined,
          model_id: options?.model_id || undefined,
          diagram_layout: options?.diagram_layout || undefined,
          settings: options?.settings || undefined,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to start bootstrapping' };
    }
  },

  async cancelBootstrap(jobId: string): Promise<{ status?: string; job_id?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/bootstrap-cancel?job_id=${encodeURIComponent(jobId)}`, {
        method: 'POST',
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to cancel bootstrapping' };
    }
  },

  async getBootstrapStatus(jobId: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/bootstrap-status?job_id=${encodeURIComponent(jobId)}`);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to get bootstrap status' };
    }
  },

  async loadHypotheses(projectPath: string, modelId: string): Promise<Hypotheses> {
    const query = new URLSearchParams({ path: projectPath, model_id: modelId });
    const response = await fetch(`${API_BASE}/project/hypotheses?${query}`);
    const result = await response.json();
    if (!response.ok || result.error) throw new Error(result.error || 'Could not load hypotheses.');
    return result;
  },

  async saveHypothesis(projectPath: string, modelId: string, effectKey: string, hypothesis: Hypothesis | null) {
    const response = await fetch(`${API_BASE}/project/hypotheses`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project_path: projectPath, model_id: modelId, effect_key: effectKey, hypothesis }),
    });
    const result = await response.json();
    if (!response.ok || result.error) throw new Error(result.error || 'Could not save the hypothesis.');
  },

  async saveSnapshot(data: {
    projectPath: string;
    name: string;
    description?: string;
    algorithm?: string;
    results: any;
    spec: any;
    diagramLayout: any;
    sourceModelId?: string;
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/save-snapshot`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: data.projectPath,
          name: data.name,
          description: data.description || '',
          algorithm: data.algorithm || 'pls',
          results: data.results,
          spec: data.spec,
          diagram_layout: data.diagramLayout,
          source_model_id: data.sourceModelId,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to save snapshot' };
    }
  },

  async listSnapshots(projectPath: string): Promise<any[]> {
    try {
      const res = await fetch(`${API_BASE}/project/list-snapshots?path=${encodeURIComponent(projectPath)}`);
      const data = await res.json();
      return Array.isArray(data) ? data : [];
    } catch (err: any) {
      console.warn('Failed to list snapshots:', err);
      return [];
    }
  },

  async getSnapshot(projectPath: string, snapshotId: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/get-snapshot?path=${encodeURIComponent(projectPath)}&snapshot_id=${encodeURIComponent(snapshotId)}`);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to get snapshot' };
    }
  },

  async deleteSnapshot(projectPath: string, snapshotId: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/delete-snapshot`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          snapshot_id: snapshotId,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to delete snapshot' };
    }
  },

  async createModelFromSnapshot(projectPath: string, snapshotId: string, newModelId: string, newModelName: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/create-model-from-snapshot`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: projectPath,
          snapshot_id: snapshotId,
          new_model_id: newModelId,
          new_model_name: newModelName,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to create model from snapshot' };
    }
  },

  async importDatasetFile(projectPath: string, filePath: string, sheet?: string): Promise<{
    id?: string; name?: string; columns?: string[]; rows?: any[][]; sheets?: string[]; warnings?: string[]; error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/project/import-dataset`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ project_path: projectPath, file_path: filePath, sheet }),
      });
      const data = await res.json();
      return res.ok ? data : { error: data.error || `Server error (${res.status})` };
    } catch (err: any) {
      return { error: err?.message || 'Failed to import the data file' };
    }
  },

  async loadStudyCatalog(projectPath: string): Promise<{
    study?: { name?: string; description?: string; study_type?: string; created_at?: string };
    models?: Array<{ id: string; name: string; type: string; dataset_id?: string | null; cataloged: boolean }>;
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/project/catalog?path=${encodeURIComponent(projectPath)}`);
      const data = await res.json();
      return res.ok ? data : { error: data.error || `Server error (${res.status})` };
    } catch (err: any) {
      return { error: err?.message || 'Failed to read the study catalog' };
    }
  },

  async saveStudyCatalog(
    projectPath: string,
    study: { name: string; description: string; study_type: string },
    models: Array<{ id: string; name: string; type: string; dataset_id: string | null }>,
  ): Promise<{ status?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/catalog`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ project_path: projectPath, study, models }),
      });
      const data = await res.json();
      return res.ok ? data : { error: data.error || `Server error (${res.status})` };
    } catch (err: any) {
      return { error: err?.message || 'Failed to save the study catalog' };
    }
  },

  async detectSmartPls(folderPath: string): Promise<{
    valid?: boolean;
    project_name?: string;
    folder_path?: string;
    models_count?: number;
    models?: Array<{ file: string; name: string }>;
    datasets_count?: number;
    datasets?: string[];
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/project/smartpls/detect`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ folder_path: folderPath }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to detect SmartPLS project' };
    }
  },

  async importSmartPls(folderPath: string, targetWorkspaceFolder?: string, workspaceName?: string): Promise<{
    status?: string;
    workspace?: {
      id: string;
      name: string;
      path: string;
      createdAt?: string;
      modifiedAt?: string;
    };
    studies?: Array<{
      id: string;
      workspaceId: string;
      name: string;
      type: string;
      description: string;
      lastModified: string;
      path: string;
      dataset_rows: number;
      dataset_columns: string[];
      createdAt?: string;
    }>;
    models?: Array<{
      id: string;
      studyId: string;
      name: string;
      type: string;
      lastModified: string;
    }>;
    imported_from?: string;
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/project/smartpls/import`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          folder_path: folderPath,
          target_workspace_folder: targetWorkspaceFolder || undefined,
          workspace_name: workspaceName || undefined,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to import SmartPLS project' };
    }
  },

  async detectFolder(folderPath: string): Promise<{
    kind?: 'cspls_workspace' | 'cspls_workspace_zip' | 'cspls_project' | 'smartpls_workspace' | 'smartpls_project' | 'unknown' | 'file' | 'not_found' | 'error';
    valid?: boolean;
    name?: string;
    path?: string;
    is_zip?: boolean;
    project_name?: string;
    projects_count?: number;
    projects?: any[];
    models_count?: number;
    datasets_count?: number;
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/workspace/detect_folder`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ folder_path: folderPath }),
      });
      return await res.json();
    } catch (err: any) {
      return { kind: 'error', error: err?.message || 'Failed to detect folder type' };
    }
  },

  async importSmartPlsWorkspace(folderPath: string): Promise<{
    status?: string;
    workspace?: {
      id: string;
      name: string;
      path: string;
      createdAt?: string;
      modifiedAt?: string;
      projects?: any[];
    };
    studies?: any[];
    models?: any[];
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/workspace/smartpls/import`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ folder_path: folderPath }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to import SmartPLS workspace' };
    }
  },

  async exportProjectZip(projectPath: string, outZipPath: string): Promise<{ status?: string; zip_path?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/project/export-zip`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path: projectPath, out_path: outZipPath, include_results: true }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to export project archive' };
    }
  },

  async exportWorkspaceZip(workspacePath: string, outZipPath: string): Promise<{ status?: string; zip_path?: string; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/workspace/export-zip`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ workspace_path: workspacePath, out_path: outZipPath }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to export workspace archive' };
    }
  },

  async importWorkspaceZip(zipPath: string, targetParentFolder?: string): Promise<{
    status?: string;
    path?: string;
    workspace?: {
      id: string;
      name: string;
      path: string;
      projects?: any[];
    };
    studies?: any[];
    models?: any[];
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/workspace/import-zip`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          zip_path: zipPath,
          target_parent_folder: targetParentFolder || undefined,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to import workspace archive' };
    }
  },

  async importProjectZip(zipPath: string, workspaceDir: string, onConflict: string = 'rename'): Promise<{
    status?: string;
    project_path?: string;
    studies?: any[];
    models?: any[];
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/project/import-zip`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          zip_path: zipPath,
          workspace_dir: workspaceDir,
          on_conflict: onConflict,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to import project archive' };
    }
  },

  async importProjectFile(filePath: string, workspaceDir: string, onConflict: string = 'rename'): Promise<{
    status?: string;
    project_path?: string;
    studies?: any[];
    models?: any[];
    error?: string;
  }> {
    try {
      const res = await fetch(`${API_BASE}/project/import-file`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          file_path: filePath,
          workspace_dir: workspaceDir,
          on_conflict: onConflict,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to import project file' };
    }
  },

  // --- Phase 3-6 Advanced PLS-SEM Analyses ---
  async analyzeIpma(data: {
    projectPath: string;
    modelId?: string;
    target: string;
    datasetId?: string;
    scaleBounds?: Record<string, any>;
    level?: string;
    settings?: {
      inner_weighting: string;
      max_iter: number;
      tolerance: number;
      missing_treatment?: string;
      initial_weights?: string;
      individual_initial_weights?: Record<string, number> | null;
      data_filter?: { column: string; value: unknown } | null;
      ipma_predecessors?: string;
    };
    spec?: any;
    columns?: string[];
    rows?: any[][];
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/analysis/ipma`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: data.projectPath,
          model_id: data.modelId || 'default',
          target: data.target,
          dataset_id: data.datasetId,
          scale_bounds: data.scaleBounds,
          level: data.level || 'both',
          settings: data.settings,
          spec: data.spec,
          columns: data.columns,
          rows: data.rows,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to run IPMA' };
    }
  },

  async analyzeCta(data: {
    projectPath: string;
    modelId?: string;
    constructId?: string;
    datasetId?: string;
    nBoot?: number;
    seed?: number;
    alpha?: number;
    parallel?: boolean;
    tails?: 'one' | 'two';
    direction?: 'positive' | 'negative';
    settings?: { data_filter?: { column: string; value: string | number | boolean } | null };
    spec?: any;
    columns?: string[];
    rows?: any[][];
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/analysis/cta`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: data.projectPath,
          model_id: data.modelId || 'default',
          construct_id: data.constructId,
          dataset_id: data.datasetId,
          n_boot: data.nBoot || 500,
          seed: data.seed ?? 42,
          alpha: data.alpha || 0.05,
          parallel: data.parallel,
          tails: data.tails,
          direction: data.direction,
          settings: data.settings,
          spec: data.spec,
          columns: data.columns,
          rows: data.rows,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to run CTA-PLS' };
    }
  },

  async analyzeMga(data: {
    projectPath: string;
    modelId?: string;
    groupCol: string;
    consistent?: boolean;
    groupValues?: any[];
    datasetId?: string;
    nBoot?: number;
    nPermutations?: number;
    seed?: number;
    alpha?: number;
    tails?: 'one' | 'two';
    direction?: 'positive' | 'negative';
    settings?: {
      inner_weighting: string;
      max_iter: number;
      tolerance: number;
      missing_treatment?: string;
      initial_weights?: string;
      individual_initial_weights?: Record<string, number> | null;
      data_filter?: { column: string; value: unknown } | null;
      ipma_predecessors?: string;
    };
    spec?: any;
    columns?: string[];
    rows?: any[][];
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/analysis/mga`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: data.projectPath,
          model_id: data.modelId || 'default',
          group_col: data.groupCol,
          settings: { ...data.settings, consistent: data.consistent ?? false },
          group_values: data.groupValues,
          dataset_id: data.datasetId,
          n_boot: data.nBoot || 500,
          n_permutations: data.nPermutations || 500,
          seed: data.seed ?? 42,
          alpha: data.alpha || 0.05,
          tails: data.tails,
          direction: data.direction,
          spec: data.spec,
          columns: data.columns,
          rows: data.rows,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to run MGA' };
    }
  },

  async generateDataGroups(data: {
    path: string;
    datasetId?: string;
    column: string;
    minSize?: number;
    maxPathsPredictors?: number;
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/data/groups/generate`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          path: data.path,
          dataset_id: data.datasetId,
          column: data.column,
          min_size: data.minSize ?? 10,
          max_paths_predictors: data.maxPathsPredictors ?? 2,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to generate data groups' };
    }
  },

  async appendDatasetColumn(data: {
    path: string;
    datasetId: string;
    columnName: string;
    values: any[];
    role?: string;
    label?: string;
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/data/append-column`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          path: data.path,
          dataset_id: data.datasetId,
          column_name: data.columnName,
          values: data.values,
          role: data.role || 'group',
          label: data.label,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to append column' };
    }
  },

  async loadCorporateReputationTemplate(path: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/project/load-template/corporate-reputation`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load Corporate Reputation template' };
    }
  },

  async getPowerTable(targetPower: number = 0.80, alpha: number = 0.05): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/power/table?target_power=${targetPower}&alpha=${alpha}`);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to fetch power table' };
    }
  },

  async analyzePca(data: { projectPath: string; modelId: string; datasetId?: string; spec?: ModelSpec; columns?: string[]; rows?: unknown[][]; settings?: { data_filter?: { column: string; value: string | number | boolean } | null } }): Promise<any> {
    try {
      const response = await fetch(`${API_BASE}/analysis/pca`, {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ project_path: data.projectPath, model_id: data.modelId, dataset_id: data.datasetId, spec: data.spec, columns: data.columns, rows: data.rows, settings: data.settings }),
      });
      return await response.json();
    } catch (err: any) { return { error: err?.message || 'Failed to run PCA' }; }
  },

  async saveGscaScoreDataset(projectPath: string, modelId?: string): Promise<{ error?: string; dataset_id?: string; dataset_name?: string; columns?: string[]; rows?: unknown[][] }> {
    const response = await fetch(`${API_BASE}/project/save-gsca-score-dataset`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project_path: projectPath, model_id: modelId || 'default' }),
    });
    return response.json();
  },

  async analyzeStructural(data: { projectPath: string; modelId: string; datasetId: string; spec: ModelSpec; diagramLayout?: unknown; type: StructuralAnalysis; settings: Record<string, unknown>; options: Record<string, unknown> }): Promise<{ error?: string; results?: unknown }> {
    const response = await fetch(`${API_BASE}/analysis/${data.type.replaceAll('_', '-')}`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project_path: data.projectPath, model_id: data.modelId, dataset_id: data.datasetId,
        spec: data.spec, diagram_layout: data.diagramLayout, settings: data.settings, options: data.options }),
    });
    return response.json();
  },

  async analyzeCbsem(data: { projectPath: string; modelId: string; datasetId?: string; spec?: ModelSpec; type: 'cbsem' | 'cbsem_bootstrap' | 'cbsem_mga' | 'cbsem_invariance' | 'cbsem_comparison' | 'cbsem_mga_comparison' | 'cbsem_pca'; diagramLayout?: unknown; settings: { missing_treatment: 'listwise' | 'none'; correlate_exogenous: boolean; max_iterations: number; gradient_tolerance: number; objective_tolerance: number }; options: { group_column?: string; other_model_id?: string; samples?: number; seed?: number; interval?: string } }): Promise<{ error?: string; results?: unknown }> {
    const route = data.type.replaceAll('_', '-');
    const response = await fetch(`${API_BASE}/analysis/${route}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project_path: data.projectPath, model_id: data.modelId, dataset_id: data.datasetId, spec: data.spec, diagram_layout: data.diagramLayout, settings: data.settings, options: data.options }),
    });
    return response.json();
  },

  async analyzePrototype(data: { projectPath: string; modelId: string; datasetId?: string; spec?: ModelSpec; columns?: string[]; rows?: unknown[][]; type: 'ordinal_pls' | 'ordinal_bootstrap' | 'experimental_fimix' | 'experimental_pos'; ordinalColumns?: string[]; options?: Record<string, number> }): Promise<any> {
    try {
      const route = data.type.replaceAll('_', '-');
      const response = await fetch(`${API_BASE}/analysis/${route}`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ project_path: data.projectPath, model_id: data.modelId, dataset_id: data.datasetId, spec: data.spec, columns: data.columns, rows: data.rows, settings: { missing_treatment: 'listwise' }, ordinal_columns: data.ordinalColumns, options: data.options }) });
      return await response.json();
    } catch (error: any) { return { error: error?.message || 'Experimental analysis failed' }; }
  },

  async predictionComparison(data: { projectPath: string; datasetId: string; snapshotIds: string[]; folds: number; repetitions: number; antecedents: 'direct' | 'early'; seed: number; resamples: number; missingTreatment: 'none' | 'listwise' }): Promise<any> {
    try {
      const response = await fetch(`${API_BASE}/analysis/compare-prediction`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ project_path: data.projectPath, dataset_id: data.datasetId, snapshot_ids: data.snapshotIds, settings: { missing_treatment: data.missingTreatment }, options: { k_folds: data.folds, repetitions: data.repetitions, antecedents: data.antecedents, seed: data.seed, cvpat_resamples: data.resamples } }) });
      return await response.json();
    } catch (error: any) { return { error: error?.message || 'Prediction comparison failed' }; }
  },
  async comparisonDatasets(projectPath: string): Promise<any[]> {
    const response = await fetch(`${API_BASE}/project/datasets?project_path=${encodeURIComponent(projectPath)}`);
    const data = await response.json();
    if (data.error) throw new Error(data.error);
    return data.datasets || [];
  },
  async analyzePredict(data: {
    projectPath: string;
    modelId: string;
    datasetId?: string;
    kFolds?: number;
    repetitions?: number;
    cvpatResamples?: number;
    seed?: number;
    antecedents?: string;
    settings?: {
      inner_weighting: string;
      max_iter: number;
      tolerance: number;
      missing_treatment?: string;
      initial_weights?: string;
      individual_initial_weights?: Record<string, number> | null;
      data_filter?: { column: string; value: unknown } | null;
      ipma_predecessors?: string;
    };
    spec?: any;
    columns?: string[];
    rows?: any[][];
  }): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/analysis/predict`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project_path: data.projectPath,
          model_id: data.modelId,
          dataset_id: data.datasetId,
          k_folds: data.kFolds || 10,
          repetitions: data.repetitions || 10,
          cvpat_resamples: data.cvpatResamples,
          seed: data.seed ?? 42,
          antecedents: data.antecedents || 'direct',
          settings: data.settings,
          spec: data.spec,
          columns: data.columns,
          rows: data.rows,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to run PLSpredict' };
    }
  },

  async generateNarrative(data: {
    results?: any;
    projectPath?: string;
    modelId?: string;
    style?: string;
    sections?: string[];
  }): Promise<{ full_text?: string; sections?: Record<string, { title: string; content: string }>; error?: string }> {
    try {
      const res = await fetch(`${API_BASE}/reporting/narrative`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          results: data.results,
          project_path: data.projectPath,
          model_id: data.modelId,
          style: data.style || 'apa',
          sections: data.sections,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to generate narrative report' };
    }
  },

  async exportTable(params: {
    projectPath: string;
    tableName: string;
    format?: string;
    decimals?: number;
    modelId?: string;
  }): Promise<Blob | { error: string }> {
    try {
      const query = new URLSearchParams({
        project_path: params.projectPath,
        table_name: params.tableName,
        format: params.format || 'csv',
        decimals: String(normalizeDecimalDigits(params.decimals ?? DEFAULT_DECIMAL_DIGITS)),
      });
      if (params.modelId) query.append('model_id', params.modelId);
      const res = await fetch(`${API_BASE}/export/table?${query.toString()}`);
      if (!res.ok) {
        const errJson = await res.json();
        return { error: errJson.error || 'Failed to export table' };
      }
      return await res.blob();
    } catch (err: any) {
      return { error: err?.message || 'Failed to export table' };
    }
  },

  // --- Data Screening Endpoints ---
  async getScreeningMissing(projectPath: string, datasetId?: string, modelId?: string, caseThreshold: number = 15.0, indicatorThreshold: number = 5.0): Promise<any> {
    try {
      let url = `${API_BASE}/screening/missing?path=${encodeURIComponent(projectPath)}&case_threshold=${caseThreshold}&indicator_threshold=${indicatorThreshold}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      if (modelId) url += `&model_id=${encodeURIComponent(modelId)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load missing data screening' };
    }
  },

  async removeFlaggedCases(projectPath: string, datasetId?: string, newDatasetName?: string): Promise<any> {
    try {
      const res = await fetch(`${API_BASE}/screening/remove-flagged-cases`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          path: projectPath,
          dataset_id: datasetId,
          new_dataset_name: newDatasetName,
        }),
      });
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to remove flagged cases' };
    }
  },

  async getScreeningPatterns(projectPath: string, datasetId?: string, modelId?: string): Promise<any> {
    try {
      let url = `${API_BASE}/screening/patterns?path=${encodeURIComponent(projectPath)}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      if (modelId) url += `&model_id=${encodeURIComponent(modelId)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load response patterns' };
    }
  },

  async getScreeningOutliers(projectPath: string, datasetId?: string, columns?: string): Promise<any> {
    try {
      let url = `${API_BASE}/screening/outliers?path=${encodeURIComponent(projectPath)}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      if (columns) url += `&columns=${encodeURIComponent(columns)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load outliers' };
    }
  },

  async getScreeningDistributions(projectPath: string, datasetId?: string, ruleSet: string = 'textbook'): Promise<any> {
    try {
      let url = `${API_BASE}/screening/distributions?path=${encodeURIComponent(projectPath)}&rule_set=${encodeURIComponent(ruleSet)}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load distributions' };
    }
  },

  async getScreeningHistogram(projectPath: string, column: string, datasetId?: string, bins: string = 'auto'): Promise<any> {
    try {
      let url = `${API_BASE}/screening/histogram?path=${encodeURIComponent(projectPath)}&column=${encodeURIComponent(column)}&bins=${encodeURIComponent(bins)}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load histogram' };
    }
  },

  async getScreeningDirectionality(projectPath: string, modelId: string, datasetId?: string): Promise<any> {
    try {
      let url = `${API_BASE}/screening/directionality?path=${encodeURIComponent(projectPath)}&model_id=${encodeURIComponent(modelId)}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load directionality' };
    }
  },

  async getDataCorrelations(projectPath: string, datasetId?: string): Promise<any> {
    try {
      let url = `${API_BASE}/data/correlations?path=${encodeURIComponent(projectPath)}`;
      if (datasetId) url += `&dataset_id=${encodeURIComponent(datasetId)}`;
      const res = await fetch(url);
      return await res.json();
    } catch (err: any) {
      return { error: err?.message || 'Failed to load correlations' };
    }
  },
};


