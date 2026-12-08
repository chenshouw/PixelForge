import { useCallback } from 'react';
import { useEditorStore } from '../store/editor';
import type {
  ConvertOptions,
  DetectionDto,
  LayerDto,
  ProtectionSource,
  ProtectionTagDto,
  RectDto,
  ResizeArgs,
} from '../types/ipc';
import { ipc } from './useIpc';

export function useImageDoc() {
  const docId = useEditorStore((state) => state.docId);
  const setDoc = useEditorStore((state) => state.setDoc);
  const setDocMeta = useEditorStore((state) => state.setDocMeta);
  const setProtection = useEditorStore((state) => state.setProtection);
  const bumpRevision = useEditorStore((state) => state.bumpRevision);

  const applyOperation = useCallback(
    <T extends {
      width: number;
      height: number;
      protection_tags: ProtectionTagDto[];
      protection_source: ProtectionSource;
      protection_warnings: string[];
    }>(result: T) => {
      setDocMeta(result.width, result.height);
      setProtection({
        tags: result.protection_tags,
        source: result.protection_source,
        warnings: result.protection_warnings,
      });
      bumpRevision();
      return result;
    },
    [bumpRevision, setDocMeta, setProtection],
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
      setProtection({
        tags: doc.protection_tags,
        source: doc.protection_source,
        warnings: doc.protection_warnings,
      });
      return doc;
    },
    [setDoc, setDocMeta, setProtection],
  );

  const detect = useCallback(async (): Promise<DetectionDto[]> => {
    const detections = await ipc.detectSensitive(requireDoc());
    return detections;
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
      bumpRevision();
      return result;
    },
    [bumpRevision, requireDoc],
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
    async (presetId: string) => {
      const result = await ipc.applyPreset(requireDoc(), presetId);
      bumpRevision();
      return result;
    },
    [bumpRevision, requireDoc],
  );

  const convert = useCallback(
    async (target: string, options?: ConvertOptions) => {
      const result = await ipc.convert(requireDoc(), { target, options });
      return result;
    },
    [requireDoc],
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

  return { docId, open, detect, mask, annotate, crop, resize, preset, convert, preview, clearMetadata };
}
