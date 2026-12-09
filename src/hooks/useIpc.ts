import { invoke } from '@tauri-apps/api/core';
import type { IpcApi } from '../types/ipc';

const call = <T>(command: string, args: Record<string, unknown> = {}) =>
  invoke<T>(command, args);

/** 组件与各视图唯一的 IPC 入口；命令名与后端 contracts.rs 保持一致。 */
export const ipc: IpcApi = {
  openImage: (path) => call('open_image', { path }),
  decodeBytes: (args) => call('decode_bytes', { args }),
  detectSensitive: (docId, options = {}) => call('detect_sensitive', { doc_id: docId, options }),
  applyMask: (docId, regions, style) => call('apply_mask', { doc_id: docId, regions, style }),
  addAnnotation: (docId, layer) => call('add_annotation', { doc_id: docId, layer }),
  updateAnnotation: (docId, layer) => call('update_annotation', { doc_id: docId, layer }),
  deleteAnnotation: (docId, layerId) => call('delete_annotation', { doc_id: docId, layer_id: layerId }),
  cropImage: (docId, rect) => call('crop_image', { doc_id: docId, rect }),
  resizeImage: (docId, args) => call('resize_image', { doc_id: docId, args }),
  applyPreset: (docId, presetId, options = {}) => call('apply_preset', {
    doc_id: docId,
    preset_id: presetId,
    options,
  }),
  renderPreview: (docId, width) => call('render_preview', { doc_id: docId, width }),
  convert: (docId, args) => call('convert', { doc_id: docId, args }),
  clearMetadata: (docId, scope) => call('clear_metadata', { doc_id: docId, scope }),
  inferSuperres: (docId, scale, modelId) =>
    call('infer_superres', { doc_id: docId, scale, model_id: modelId }),
  inpaint: (docId, args) => call('inpaint', { doc_id: docId, args }),
  matting: (docId, options = {}) => call('matting', { doc_id: docId, options }),
  buildAnimation: (frames, timeline, output) => call('build_animation', { frames, timeline, output }),
  runBatch: (args) => call('run_batch', { args }),
  cancelJob: (jobId) => call('cancel_job', { job_id: jobId }),
  saveRecipe: (recipe) => call('save_recipe', { recipe }),
  listRecipes: () => call('list_recipes'),
  renameOutput: (docId, pattern) => call('rename_output', { doc_id: docId, pattern }),
  downloadModel: (modelId) => call('download_model', { model_id: modelId }),
  exportMetrics: () => call('export_metrics'),
};

export function useIpc() {
  return ipc;
}
