export type ImageFormat =
  | 'png' | 'jpeg' | 'webp' | 'avif' | 'heic' | 'jxl' | 'jp2'
  | 'tiff' | 'gif' | 'apng' | 'ico' | 'svg' | 'pdf' | 'raw' | 'bmp' | 'unknown';

export type LayerKind = 'rectangle' | 'arrow' | 'number' | 'brush' | 'text' | 'mosaic';

export interface NormalizedRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Layer {
  id: string;
  kind: LayerKind;
  rect: NormalizedRect;
  style: Record<string, unknown>;
  z_order: number;
  visible: boolean;
}

export interface Operation {
  op_type: string;
  params: Record<string, unknown>;
}

export interface ProtectionTag {
  rect: NormalizedRect;
  format_version: number;
  app_version: string;
}

export interface JobStatusInfo {
  waiting: 'waiting';
  running: 'running';
  succeeded: 'succeeded';
  failed: 'failed';
  skipped: 'skipped';
}

export type JobStatus = JobStatusInfo[keyof JobStatusInfo];

export interface Job {
  id: string;
  kind: string;
  status: JobStatus;
  progress: number;
  stage: string;
  created_at: string;
}
