import { useState } from 'react';
import { ImageCanvas } from '../components/canvas/ImageCanvas';
import { DetectPanel } from '../components/panels/DetectPanel';
import { LayerPanel } from '../components/panels/LayerPanel';
import { ProtectionPanel } from '../components/panels/ProtectionPanel';
import { ConfirmDialog } from '../components/common/ConfirmDialog';
import { useImageDoc } from '../hooks/useImageDoc';
import { useEditorStore } from '../store/editor';
import type { DetectionDto, LayerDto, RectDto } from '../types/ipc';
import { formatIpcError } from '../utils/error';
import { needsUnprotectedConfirmation, type SidecarMode } from '../utils/protection';

type AsyncAction = () => Promise<unknown>;

const OUTPUT_FORMATS = [
  { value: 'png', label: 'PNG（无损）' },
  { value: 'jpeg', label: 'JPEG（有损）' },
  { value: 'webp', label: 'WebP（有损）' },
  { value: 'bmp', label: 'BMP（无损）' },
];

/**
 * 单图编辑视图：负责表单和交互状态，所有后端调用经 useImageDoc 发出。
 */
export function EditorView() {
  const { docId, open, detect, mask, annotate, crop, resize, preset, convert, preview } =
    useImageDoc();
  const docSize = useEditorStore((state) => state.docSize);
  const revision = useEditorStore((state) => state.opRevision);
  const selection = useEditorStore((state) => state.selection);
  const setSelection = useEditorStore((state) => state.setSelection);
  const protectionTags = useEditorStore((state) => state.protectionTags);
  const protectionSource = useEditorStore((state) => state.protectionSource);
  const protectionWarnings = useEditorStore((state) => state.protectionWarnings);
  const [path, setPath] = useState('');
  const [detections, setDetections] = useState<DetectionDto[]>([]);
  const [layers, setLayers] = useState<LayerDto[]>([]);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [maskStyle, setMaskStyle] = useState('pixel');
  const [target, setTarget] = useState('png');
  const [quality, setQuality] = useState(90);
  const [outputPath, setOutputPath] = useState('');
  const [overwrite, setOverwrite] = useState(false);
  const [sidecarMode, setSidecarMode] = useState<SidecarMode>('auto');
  const [allowUnprotected, setAllowUnprotected] = useState(false);
  const [resizeWidth, setResizeWidth] = useState(1280);
  const [confirmExport, setConfirmExport] = useState(false);
  const [confirmUnprotected, setConfirmUnprotected] = useState(false);
  const needsUnprotectedConfirm = needsUnprotectedConfirmation({
    target,
    tagCount: protectionTags.length,
    sidecarMode,
  });

  const run = async (action: AsyncAction) => {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      setMessage(formatIpcError(error));
    } finally {
      setBusy(false);
    }
  };

  const requireSelection = (): RectDto => {
    if (!selection) throw new Error('请先在图片上拖动选择区域');
    return selection;
  };

  return (
    <section className="view">
      <header className="view-header">
        <div>
          <h2>单图编辑</h2>
          <p className="muted">打开真实图片，完成裁剪、缩放、不可逆打码与导出</p>
        </div>
        <div className="toolbar">
          <input
            aria-label="图片路径"
            value={path}
            placeholder="输入本地 PNG / JPEG / WebP 图片路径"
            onChange={(event) => setPath(event.target.value)}
          />
          <button type="button" disabled={busy || !path.trim()} onClick={() => void run(async () => {
            const doc = await open(path.trim());
            setMessage(`已打开 ${doc.width}×${doc.height} 图片；原始文件不会被修改`);
          })}>打开</button>
          <button type="button" disabled={busy || !docId} onClick={() => void run(async () => {
            const result = await detect();
            setDetections(result);
            setMessage('OCR 与规则识别将在下一阶段接入；当前可手动框选打码');
          })}>识别敏感信息</button>
        </div>
      </header>

      <div className="workspace">
        <div className="canvas-column">
          <ImageCanvas
            docId={docId}
            width={docSize.width}
            height={docSize.height}
            revision={revision}
            loadPreview={preview}
            onSelectRect={setSelection}
            selectedRect={selection}
          />
          <div className="toolbar">
            <select aria-label="打码样式" value={maskStyle} onChange={(event) => setMaskStyle(event.target.value)}>
              <option value="pixel">马赛克</option>
              <option value="solid">纯黑覆盖</option>
            </select>
            <button type="button" disabled={busy || !docId || !selection} onClick={() => void run(async () => {
              const result = await mask([requireSelection()], maskStyle);
              setSelection(null);
              setMessage(result.message);
            })}>打码选中区域</button>
            <button type="button" disabled={busy || !docId || !selection} onClick={() => void run(async () => {
              const result = await crop(requireSelection());
              setSelection(null);
              setMessage(result.message);
            })}>裁剪到选区</button>
          </div>
          <div className="toolbar">
            <label className="inline-field">
              宽度
              <input
                type="number"
                min={1}
                max={20000}
                value={resizeWidth}
                onChange={(event) => setResizeWidth(Math.max(1, Number(event.target.value)))}
              />
            </label>
            <button type="button" disabled={busy || !docId} onClick={() => void run(async () => {
              const result = await resize({ width: resizeWidth, algorithm: 'lanczos' });
              setMessage(result.message);
            })}>等比缩放</button>
            <button type="button" disabled={busy || !docId} onClick={() => void run(async () => {
              const layer = await annotate({
                id: '',
                kind: 'rectangle',
                rect: { x: 0.2, y: 0.2, width: 0.3, height: 0.2 },
                style: { color: '#ff4d4f' },
                z_order: layers.length + 1,
                visible: true,
              });
              setLayers((current) => [...current, layer]);
              setMessage('矢量图层已保存到文档；画布合成将在标注任务中接入');
            })}>添加示例标注</button>
            <button type="button" disabled={busy || !docId} onClick={() => void run(async () => {
              await preset('blog');
              setMessage('场景预设目前仅保存参数，真实样式渲染将在 T-019 接入');
            })}>套用预设（待接入）</button>
          </div>
          <p className="status" role="status">{message}</p>
        </div>

        <div className="side-column">
          <div className="panel">
            <h3>导出图片</h3>
            <div className="form-grid">
              <label className="field">
                目标格式
                <select value={target} onChange={(event) => setTarget(event.target.value)}>
                  {OUTPUT_FORMATS.map((format) => (
                    <option key={format.value} value={format.value}>{format.label}</option>
                  ))}
                </select>
              </label>
              {(target === 'jpeg' || target === 'webp') && (
                <label className="field">
                  质量：{quality}
                  <input type="range" min={1} max={100} value={quality}
                    onChange={(event) => setQuality(Number(event.target.value))} />
                </label>
              )}
              <label className="field">
                输出完整路径（可留空）
                <input value={outputPath} placeholder="留空则导出到应用数据目录 exports"
                  onChange={(event) => setOutputPath(event.target.value)} />
              </label>
              <label className="field">
                保护标记 / 侧车
                <select value={sidecarMode} onChange={(event) => {
                  setSidecarMode(event.target.value as SidecarMode);
                  setAllowUnprotected(false);
                }}>
                  <option value="auto">自动：PNG/JPEG/WebP 内嵌，其他格式写侧车</option>
                  <option value="always">始终额外写入 .pfprotect 侧车</option>
                  <option value="never">不写侧车（可内嵌格式仍内嵌）</option>
                </select>
              </label>
              <label className="checkbox">
                <input type="checkbox" checked={overwrite} onChange={(event) => setOverwrite(event.target.checked)} />
                允许覆盖已存在的非源文件及侧车
              </label>
              {needsUnprotectedConfirm && (
                <label className="checkbox danger-check">
                  <input type="checkbox" checked={allowUnprotected}
                    onChange={(event) => setAllowUnprotected(event.target.checked)} />
                  我明确要求导出无跨会话保护的 BMP 成品，理解侧车缺失后无法恢复保护区域
                </label>
              )}
              <button type="button" disabled={busy || !docId} onClick={() => {
                if (needsUnprotectedConfirm && !allowUnprotected) {
                  setConfirmUnprotected(true);
                  return;
                }
                setConfirmExport(true);
              }}>
                导出当前工作副本
              </button>
              <p className="muted">导出会重新编码，不复制源文件 EXIF/GPS；PixelForge 私有保护标记会保留。</p>
            </div>
          </div>
          <DetectPanel detections={detections} onConfirm={(regions) => void run(async () => {
            const result = await mask(regions, maskStyle);
            setMessage(result.message);
          })} />
          <ProtectionPanel tagCount={protectionTags.length} source={protectionSource}
            warnings={protectionWarnings} />
          <LayerPanel layers={layers} onSelect={(id) => setMessage(`选中图层 ${id}`)} />
        </div>
      </div>

      <ConfirmDialog
        open={confirmExport}
        title="导出前权利确认"
        message="请确认你对图片中可识别内容拥有处理与导出权利。打码直接覆盖像素且不可撤销；原始文件不会被覆盖。"
        onCancel={() => setConfirmExport(false)}
        onConfirm={() => void run(async () => {
          try {
            const result = await convert(target, {
              quality,
              overwrite,
              output_path: outputPath.trim() || undefined,
              matte: '#ffffff',
              sidecar: sidecarMode,
              allow_unprotected: allowUnprotected,
            });
            setConfirmExport(false);
            setMessage(`${result.message}：${result.output_path ?? '已导出'}`);
          } catch (error) {
            setMessage(formatIpcError(error));
          }
        })}
      />

      <ConfirmDialog
        open={confirmUnprotected}
        title="确认导出无保护标记的成品？"
        message="当前选择不会为 BMP 成品写入 .pfprotect 侧车。文件移动、重命名或侧车丢失后，重新打开将无法恢复打码保护区域，去水印功能也不会再拦截这些区域。仅在你明确接受该风险时继续。"
        onCancel={() => setConfirmUnprotected(false)}
        onConfirm={() => {
          setAllowUnprotected(true);
          setConfirmUnprotected(false);
          setConfirmExport(true);
        }}
      />
    </section>
  );
}
