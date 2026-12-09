import type { ImageFormat, Job, JobStatus, LayerKind, NormalizedRect, ProtectionTag } from './domain';

export type ProtectionTagDto = ProtectionTag;
export type ProtectionSource = 'none' | 'embedded' | 'sidecar' | 'embedded_with_sidecar';

export const IPC_EVENTS = {
  jobProgress: 'job:progress',
  jobStatus: 'job:status',
  jobFinished: 'job:finished',
  detectComplete: 'detect:complete',
  modelDownloadProgress: 'model:download-progress',
} as const;

export interface ErrorPayload {
  code: string;
  message: string;
}

export type RectDto = NormalizedRect;

export interface PointDto {
  x: number;
  y: number;
}

export interface LayerDto {
  id: string;
  kind: LayerKind;
  rect: RectDto;
  /** 箭头两个端点或画笔有序轨迹；其它类型为空。 */
  points: PointDto[];
  style: Record<string, unknown>;
  style_reference_height?: number | null;
  z_order: number;
  visible: boolean;
}

export interface ImageDocDto {
  id: string;
  source_path: string;
  format: ImageFormat;
  width: number;
  height: number;
  layers: LayerDto[];
  operations: Record<string, unknown>[];
  protection_tags: ProtectionTagDto[];
  protection_source: ProtectionSource;
  protection_warnings: string[];
  created_at: string;
}

export interface DetectionDto {
  kind: string;
  text: string;
  rect: RectDto;
  confidence: number;
}

export interface OperationResultDto {
  doc_id: string;
  output_path: string | null;
  message: string;
  width: number;
  height: number;
  layers: LayerDto[];
  protection_tags: ProtectionTagDto[];
  protection_source: ProtectionSource;
  protection_warnings: string[];
}

export interface OutputDto {
  format: string;
  output_path: string | null;
  message: string;
  layers: LayerDto[];
  protection_tags: ProtectionTagDto[];
  protection_source: ProtectionSource;
  protection_warnings: string[];
  width: number;
  height: number;
}

export interface RecipeDto {
  id: string;
  name: string;
  tags: string[];
  version: number;
  conditions: Record<string, unknown>;
  operations: Record<string, unknown>[];
  variables: Record<string, string>;
  created_at: string;
}

export interface LocalMetricsDto {
  date: string;
  counters: Record<string, number>;
}

export interface DecodeBytesArgs {
  bytes: number[];
  format_hint: string;
}

export interface ResizeArgs {
  width?: number;
  height?: number;
  algorithm?: string;
}

export interface ConvertOptions {
  /** 完整输出路径；省略时由后端写入应用数据目录的 exports。 */
  output_path?: string;
  /** JPEG/WebP 编码质量，1-100。 */
  quality?: number;
  /** 是否允许覆盖已存在的非源文件。 */
  overwrite?: boolean;
  /** JPEG 透明区域铺底色，格式为 #RRGGBB。 */
  matte?: string;
  /** auto=内嵌优先/必要时侧车；always=额外写侧车；never=不写侧车。 */
  sidecar?: 'auto' | 'always' | 'never';
  /** 有保护区域时，明确允许导出无跨会话标记的成品。 */
  allow_unprotected?: boolean;
  /** 明确确认把可见马赛克图层烘焙为不可逆像素覆盖。 */
  bake_mosaic?: boolean;
}

export interface ConvertArgs {
  target: string;
  options?: ConvertOptions;
}

export interface PresetOptions {
  strength?: number;
  padding?: number;
  radius?: number;
  shadow?: number;
  border_width?: number;
  background?: string;
  border_color?: string;
  watermark?: boolean;
  watermark_text?: string;
  watermark_position?: 'bottom_right' | 'bottom_left' | 'top_right' | 'top_left';
  watermark_opacity?: number;
}

export interface InpaintArgs {
  regions: RectDto[];
  mode: string;
}

export interface BatchArgs {
  recipe_id: string;
  inputs: string[];
  options?: Record<string, unknown>;
}

export interface JobProgressPayload {
  job_id: string;
  percent: number;
  stage: string;
}

export interface JobStatusPayload {
  job_id: string;
  status: JobStatus;
}

export interface JobFinishedPayload {
  job_id: string;
  result: string | null;
  error: string | null;
}

export interface DetectCompletePayload {
  doc_id: string;
  detections: Record<string, unknown>[];
}

export interface ModelDownloadProgressPayload {
  model_id: string;
  percent: number;
}

export interface IpcApi {
  openImage(path: string): Promise<ImageDocDto>;
  decodeBytes(args: DecodeBytesArgs): Promise<ImageDocDto>;
  detectSensitive(docId: string, options?: Record<string, unknown>): Promise<DetectionDto[]>;
  applyMask(docId: string, regions: RectDto[], style: string): Promise<OperationResultDto>;
  addAnnotation(docId: string, layer: LayerDto): Promise<LayerDto>;
  updateAnnotation(docId: string, layer: LayerDto): Promise<LayerDto>;
  deleteAnnotation(docId: string, layerId: string): Promise<OperationResultDto>;
  cropImage(docId: string, rect: RectDto): Promise<OperationResultDto>;
  resizeImage(docId: string, args: ResizeArgs): Promise<OperationResultDto>;
  applyPreset(docId: string, presetId: string, options?: PresetOptions): Promise<OperationResultDto>;
  renderPreview(docId: string, width: number): Promise<string>;
  convert(docId: string, args: ConvertArgs): Promise<OutputDto>;
  clearMetadata(docId: string, scope: string): Promise<OperationResultDto>;
  inferSuperres(docId: string, scale: number, modelId: string): Promise<string>;
  inpaint(docId: string, args: InpaintArgs): Promise<string>;
  matting(docId: string, options?: Record<string, unknown>): Promise<string>;
  buildAnimation(frames: string[], timeline: Record<string, unknown>, output: string): Promise<string>;
  runBatch(args: BatchArgs): Promise<string>;
  cancelJob(jobId: string): Promise<boolean>;
  saveRecipe(recipe: RecipeDto): Promise<string>;
  listRecipes(): Promise<RecipeDto[]>;
  renameOutput(docId: string, pattern: string): Promise<string>;
  downloadModel(modelId: string): Promise<string>;
  exportMetrics(): Promise<LocalMetricsDto>;
}

export type { Job };
