import { api } from './api';
import { processData } from './dataset-parser';
import { useStore, type Model, type Study } from '../store';

/**
 * Keeps each study's `.stsm` file self-contained.
 *
 * Study details and model names/families used to live only in this app's local
 * storage, so a study copied, exported or opened on another computer lost them.
 * The engine now stores a catalog inside the study file. This module
 *  - merges that catalog into the app when a study is opened or imported, and
 *  - writes the app's current model list back whenever it changes.
 * A study is only written after its catalog has been read, so a study opened on
 * a new machine is never overwritten with an empty model list.
 */

const reconciled = new Set<string>();
const lastPushed = new Map<string, string>();
const timers = new Map<string, ReturnType<typeof setTimeout>>();

function catalogFor(studyId: string) {
  const state = useStore.getState();
  const study = state.studies.find(s => s.id === studyId);
  if (!study?.path) return null;
  const models = state.models
    .filter(m => m.studyId === studyId)
    .map(m => ({ id: m.id, name: m.name, type: m.type, dataset_id: m.datasetId ?? null }));
  const payload = {
    study: { name: study.name, description: study.description ?? '', study_type: study.type ?? '' },
    models,
  };
  return { path: study.path, payload, signature: JSON.stringify(payload) };
}

function schedulePush(studyId: string) {
  clearTimeout(timers.get(studyId));
  timers.set(studyId, setTimeout(async () => {
    timers.delete(studyId);
    const current = catalogFor(studyId);
    if (!current || lastPushed.get(studyId) === current.signature) return;
    const res = await api.saveStudyCatalog(current.path, current.payload.study, current.payload.models);
    if (res.error) {
      console.warn('Could not save the study catalog:', res.error);
      return;
    }
    lastPushed.set(studyId, current.signature);
  }, 400));
}

/** Reads the catalog stored in a study and adds any models the app does not know. */
export async function reconcileStudy(studyId: string): Promise<void> {
  if (reconciled.has(studyId)) return;
  const study = useStore.getState().studies.find(s => s.id === studyId);
  if (!study?.path) return;
  const catalog = await api.loadStudyCatalog(study.path);
  if (catalog.error || !catalog.models) return; // never write a study whose catalog we could not read
  const state = useStore.getState();
  const known = new Set(state.models.filter(m => m.studyId === studyId).map(m => m.id));
  for (const m of catalog.models) {
    if (!known.has(m.id)) {
      state.addModel({ id: m.id, studyId, name: m.name, type: m.type, datasetId: m.dataset_id ?? undefined, lastModified: 'Just now' });
    }
  }
  const description = catalog.study?.description;
  if (description && !study.description) {
    useStore.setState(s => ({ studies: s.studies.map(x => (x.id === studyId ? { ...x, description } : x)) }));
  }
  reconciled.add(studyId);
  schedulePush(studyId); // backfills studies created before the catalog existed
}

/** Adds the studies, all of their datasets, and their models returned by an import. */
export async function hydrateImportedStudies(
  res: { studies?: any[]; models?: any[] },
  workspaceId: string,
): Promise<void> {
  const studies: any[] = res.studies ?? [];
  const state = useStore.getState();
  for (const s of studies) {
    const study: Study = {
      id: s.id,
      workspaceId,
      name: s.name,
      type: s.type || 'PLS-SEM',
      description: s.description || '',
      lastModified: s.lastModified || 'Just now',
      path: s.path,
      createdAt: s.createdAt ?? undefined,
      isArchived: Boolean(s.isArchived),
      archivedAt: s.archivedAt,
    };
    state.addStudy(study);
    try {
      const list = await api.listProjectDatasets(study.path);
      const parsed: ReturnType<typeof processData>[] = [];
      for (const info of list.datasets ?? []) {
        const data = await api.loadProjectData(study.path, info.id);
        if (!Array.isArray(data.columns) || !Array.isArray(data.rows)) continue;
        const dataset = processData(data.dataset_name || info.name, data.columns, data.rows);
        dataset.id = data.id ?? info.id;
        dataset.dataGroups = data.dataGroups || data.data_groups || [];
        parsed.push(dataset);
      }
      if (parsed.length > 0) state.setStudyDatasets(study.id, parsed);
    } catch (e) {
      console.warn('Could not load data for study', study.name, e);
    }
  }
  const known = new Set(useStore.getState().models.map(m => m.id));
  for (const m of res.models ?? []) {
    if (known.has(m.id)) continue;
    const model: Model = { id: m.id, studyId: m.studyId, name: m.name, type: m.type || 'PLS-SEM', datasetId: m.datasetId ?? undefined, lastModified: 'Just now' };
    state.addModel(model);
  }
  for (const s of studies) reconciled.add(s.id);
  const firstActive = studies.find(s => !s.isArchived) ?? studies[0];
  if (firstActive) state.setActiveStudy(firstActive.id);
}

let started = false;

/** Starts catalog syncing; call once after the engine connection is ready. */
export function startCatalogSync(): void {
  if (started) return;
  started = true;
  const initial = useStore.getState().activeStudyId;
  if (initial) void reconcileStudy(initial);
  useStore.subscribe((state, prev) => {
    if (state.activeStudyId && state.activeStudyId !== prev.activeStudyId) {
      void reconcileStudy(state.activeStudyId);
    }
    if (state.models !== prev.models || state.studies !== prev.studies) {
      for (const id of reconciled) schedulePush(id);
    }
  });
}
