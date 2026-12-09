import { useCallback } from 'react';
import { useEditorStore } from '../store/editor';
import type {
  ConvertOptions,
  DetectionDto,
  LayerDto,
  OperationResultDto,
  PresetOptions,
  RectDto,
  ResizeArgs,
} from '../types/ipc';
import { ipc } from './useIpc';

/**
 * 单图文档的唯一业务 hooks 入口。
 *
 * 所有服务端操作完成后都以 DTO 为准同步 store；组件不直接调用 IPC，
 * 也不在失败时提交乐观更新。
 */
export function useImageDoc() {
  const docId = useEditorStore((state) => state.docId);
  const setDoc = useEditorStore((state) => state.setDoc);
  const setDocMeta = useEditorStore((state) => state.setDocMeta);
  const setLayers = useEditorStore((state) => state.setLayers);
  const upsertLayer = useEditorStore((state) => state.upsertLayer);
  const removeLayer = useEditorStore((state) => state.removeLayer);
  const setProtection = useEditorStore((state) => state.setProtection);
  const bumpRevision = useEditorStore((state) => state.bumpRevision);

  const applyOperation = useCallback(
    <T extends OperationResultDto>(result: T) => {
      setDocMeta(result.width, result.height);
      setLayers(result.layers);
      setProtection({
        tags: result.protection_tags,
        source: result.protection_source,
        warnings: result.protection_warnings,
      });
      bumpRevision();
      return result;
    },
    [bumpRevision, setDocMeta, setLayers, setProtection],
  );

  const requireDoc = useCallback(() => {
    if (!docId) throw new Error('请先打开图片');
    return docId;
  }, [docId]);

  const open = useCallback(
    async (path: string) => {
      const doc = await ipc.openImage(path);
      setDoc(doc.id);
      setDocMeta(doc.width, doc.height);
      setLayers(doc.layers, null);
      setProtection({
        tags: doc.protection_tags,
        source: doc.protection_source,
        warnings: doc.protection_warnings,
      });
      bumpRevision();
      return doc;
    },
    [bumpRevision, setDoc, setDocMeta, setLayers, setProtection],
  );

  const detect = useCallback(async (): Promise<DetectionDto[]> => {
    return ipc.detectSensitive(requireDoc());
  }, [requireDoc]);

  const mask = useCallback(
    async (regions: RectDto[], style: string) => {
      const result = await ipc.applyMask(requireDoc(), regions, style);
      return applyOperation(result);
    },
    [applyOperation, requireDoc],
  );

  const annotate = useCallback(
    async (layer: LayerDto) => {
      const result = await ipc.addAnnotation(requireDoc(), layer);
      upsertLayer(result);
      return result;
    },
    [requireDoc, upsertLayer],
  );

  const updateAnnotation = useCallback(
    async (layer: LayerDto) => {
      const result = await ipc.updateAnnotation(requireDoc(), layer);
      upsertLayer(result);
      return result;
    },
    [requireDoc, upsertLayer],
  );

  const deleteAnnotation = useCallback(
    async (layerId: string) => {
      const result = await ipc.deleteAnnotation(requireDoc(), layerId);
      removeLayer(layerId);
      setLayers(result.layers);
      setProtection({
        tags: result.protection_tags,
        source: result.protection_source,
        warnings: result.protection_warnings,
      });
      return result;
    },
    [removeLayer, requireDoc, setLayers, setProtection],
  );

  const crop = useCallback(
    async (rect: RectDto) => {
      const result = await ipc.cropImage(requireDoc(), rect);
      return applyOperation(result);
    },
    [applyOperation, requireDoc],
  );

  const resize = useCallback(
    async (args: ResizeArgs) => {
      const result = await ipc.resizeImage(requireDoc(), args);
      return applyOperation(result);
    },
    [applyOperation, requireDoc],
  );

  const preset = useCallback(
    async (presetId: string, options?: PresetOptions) => {
      const result = await ipc.applyPreset(requireDoc(), presetId, options);
      return applyOperation(result);
    },
    [applyOperation, requireDoc],
  );

  const convert = useCallback(
    async (target: string, options?: ConvertOptions) => {
      const result = await ipc.convert(requireDoc(), { target, options });
      setDocMeta(result.width, result.height);
      setLayers(result.layers);
      setProtection({
        tags: result.protection_tags,
        source: result.protection_source,
        warnings: result.protection_warnings,
      });
      bumpRevision();
      return result;
    },
    [bumpRevision, requireDoc, setDocMeta, setLayers, setProtection],
  );

  const preview = useCallback(
    async (width = 1600) => ipc.renderPreview(requireDoc(), width),
    [requireDoc],
  );

  const clearMetadata = useCallback(async (scope: string) => {
    const result = await ipc.clearMetadata(requireDoc(), scope);
    bumpRevision();
    return result;
  }, [bumpRevision, requireDoc]);

  return {
    docId,
    open,
    detect,
    mask,
    annotate,
    updateAnnotation,
    deleteAnnotation,
    crop,
    resize,
    preset,
    convert,
    preview,
    clearMetadata,
  };
}
