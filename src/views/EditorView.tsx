import { useEffect, useState } from 'react';
import { ImageCanvas } from '../components/canvas/ImageCanvas';
import { DetectPanel } from '../components/panels/DetectPanel';
import { LayerPanel } from '../components/panels/LayerPanel';
import { ProtectionPanel } from '../components/panels/ProtectionPanel';
import { PresetPanel } from '../components/panels/PresetPanel';
import { ConfirmDialog } from '../components/common/ConfirmDialog';
import { useImageDoc } from '../hooks/useImageDoc';
import { useEditorStore, type EditorTool } from '../store/editor';
import type { DetectionDto, LayerDto, PresetOptions, RectDto } from '../types/ipc';
import type { ScenePresetId } from '../utils/preset';
import { formatIpcError } from '../utils/error';
import { needsUnprotectedConfirmation, type SidecarMode } from '../utils/protection';
import { layerLabel } from '../utils/annotation';

type AsyncAction = () => Promise<unknown>;

const OUTPUT_FORMATS = [
  { value: 'png', label: 'PNG（无损）' },
  { value: 'jpeg', label: 'JPEG（有损）' },
  { value: 'webp', label: 'WebP（有损）' },
  { value: 'bmp', label: 'BMP（无损）' },
];

const TOOLS: { value: EditorTool; label: string }[] = [
  { value: 'select', label: '选择/移动' },
  { value: 'rectangle', label: '矩形' },
  { value: 'arrow', label: '箭头' },
  { value: 'number', label: '序号' },
  { value: 'brush', label: '画笔' },
  { value: 'text', label: '文字' },
  { value: 'mosaic', label: '马赛克' },
  { value: 'crop', label: '裁剪框' },
  { value: 'mask', label: '打码框' },
];

/** 单图编辑视图：负责表单与确认状态，所有后端调用经 useImageDoc。 */
export function EditorView() {
  const {
    docId, open, detect, mask, annotate, updateAnnotation, deleteAnnotation,
    crop, resize, preset, convert, preview,
  } = useImageDoc();
  const docSize = useEditorStore((state) => state.docSize);
  const revision = useEditorStore((state) => state.opRevision);
  const selection = useEditorStore((state) => state.selection);
  const setSelection = useEditorStore((state) => state.setSelection);
  const layers = useEditorStore((state) => state.layers);
  const selectedLayerId = useEditorStore((state) => state.selectedLayerId);
  const selectLayer = useEditorStore((state) => state.selectLayer);
  const activeTool = useEditorStore((state) => state.activeTool);
  const setTool = useEditorStore((state) => state.setTool);
  const protectionTags = useEditorStore((state) => state.protectionTags);
  const protectionSource = useEditorStore((state) => state.protectionSource);
  const protectionWarnings = useEditorStore((state) => state.protectionWarnings);
  const [path, setPath] = useState('');
  const [detections, setDetections] = useState<DetectionDto[]>([]);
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
  const [newText, setNewText] = useState('文字说明');
  const [confirmExport, setConfirmExport] = useState(false);
  const [confirmUnprotected, setConfirmUnprotected] = useState(false);
  const [confirmMosaic, setConfirmMosaic] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<LayerDto | null>(null);
  const visibleMosaicCount = layers.filter((layer) => layer.visible && layer.kind === 'mosaic').length;
  const needsUnprotectedConfirm = needsUnprotectedConfirmation({
    target,
    tagCount: protectionTags.length + visibleMosaicCount,
    sidecarMode,
  });

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      const targetElement = event.target as HTMLElement | null;
      if (targetElement?.matches('input, textarea, select, [contenteditable="true"]')) return;
      if (event.key === 'Escape') {
        selectLayer(null);
        setSelection(null);
        return;
      }
      if ((event.key === 'Delete' || event.key === 'Backspace') && selectedLayerId && !busy) {
        const layer = layers.find((item) => item.id === selectedLayerId);
        if (layer) {
          event.preventDefault();
          setPendingDelete(layer);
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [busy, layers, selectedLayerId, selectLayer, setSelection]);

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

  const requestExport = () => {
    if (visibleMosaicCount > 0) {
      setConfirmMosaic(true);
      return;
    }
    if (needsUnprotectedConfirm && !allowUnprotected) {
      setConfirmUnprotected(true);
      return;
    }
    setConfirmExport(true);
  };

  const performExport = async (bakeMosaic: boolean) => {
    const result = await convert(target, {
      quality,
      overwrite,
      output_path: outputPath.trim() || undefined,
      matte: '#ffffff',
      sidecar: sidecarMode,
      allow_unprotected: allowUnprotected,
      bake_mosaic: bakeMosaic,
    });
    setConfirmExport(false);
    setConfirmMosaic(false);
    setMessage(`${result.message}：${result.output_path ?? '已导出'}`);
  };

  return (
    <section className="view">
      <header className="view-header">
        <div>
          <h2>单图编辑</h2>
          <p className="muted">真实预览、六类标注、裁剪缩放、不可逆打码与导出</p>
        </div>
        <div className="toolbar">
          <input aria-label="图片路径" value={path}
            placeholder="输入本地 PNG / JPEG / WebP 图片路径"
            onChange={(event) => setPath(event.target.value)} />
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
          {activeTool === 'text' && (
            <label className="inline-field text-create-field">
              文字内容
              <input aria-label="新标注文字" value={newText} maxLength={2000}
                onChange={(event) => setNewText(event.target.value)} />
              <span className="muted">输入后在图片上拖出文字区域</span>
            </label>
          )}
          <div className="toolbar annotation-tools" aria-label="标注工具">
            {TOOLS.map((tool) => (
              <button key={tool.value} type="button"
                className={activeTool === tool.value ? 'active-tool' : 'secondary'}
                disabled={busy || !docId}
                onClick={() => setTool(tool.value)}>
                {tool.label}
              </button>
            ))}
          </div>
          <ImageCanvas
            docId={docId}
            width={docSize.width}
            height={docSize.height}
            revision={revision}
            layers={layers}
            selectedLayerId={selectedLayerId}
            activeTool={activeTool}
            loadPreview={preview}
            onSelectRect={setSelection}
            selectedRect={selection}
            onSelectLayer={selectLayer}
            onCreateLayer={async (layer) => {
              if (layer.kind === 'text') {
                if (!newText.trim()) throw new Error('请先输入非空文字内容，再拖出文字区域');
                layer = { ...layer, style: { ...layer.style, text: newText } };
              }
              const saved = await annotate(layer);
              setMessage(`${layerLabel(saved.kind)}标注已添加，可继续拖动或在右侧修改`);
              return saved;
            }}
            onChangeLayer={async (layer) => {
              const saved = await updateAnnotation(layer);
              setMessage('标注已更新');
              return saved;
            }}
            onInteractionError={setMessage}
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
              <input type="number" min={1} max={20000} value={resizeWidth}
                onChange={(event) => setResizeWidth(Math.max(1, Number(event.target.value)))} />
            </label>
            <button type="button" disabled={busy || !docId} onClick={() => void run(async () => {
              const result = await resize({ width: resizeWidth, algorithm: 'lanczos' });
              setMessage(result.message);
            })}>等比缩放</button>
            <span className="muted">场景预设已移至右侧“场景预设”面板</span>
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
                  我明确要求导出无跨会话保护的成品，理解侧车缺失后无法恢复保护区域
                </label>
              )}
              <button type="button" disabled={busy || !docId} onClick={requestExport}>
                导出当前工作副本
              </button>
              <p className="muted">导出会合成普通标注并重新编码，不复制源图 EXIF/GPS；可见马赛克需单独确认烘焙。</p>
            </div>
          </div>
          <DetectPanel detections={detections} onConfirm={(regions) => void run(async () => {
            const result = await mask(regions, maskStyle);
            setMessage(result.message);
          })} />
          <PresetPanel disabled={!docId} busy={busy} onError={setMessage}
            onApply={async (presetId: ScenePresetId, options: PresetOptions) => {
              await run(async () => {
                const result = await preset(presetId, options);
                setSelection(null);
                setMessage(result.message);
              });
            }} />
          <ProtectionPanel tagCount={protectionTags.length} source={protectionSource}
            warnings={protectionWarnings} />
          <LayerPanel layers={layers} selectedId={selectedLayerId} busy={busy}
            onSelect={selectLayer}
            onDelete={setPendingDelete}
            onChange={(layer) => void run(async () => {
              await updateAnnotation(layer);
              setMessage('图层已更新');
            })} />
        </div>
      </div>

      <ConfirmDialog
        open={Boolean(pendingDelete)}
        title="删除标注图层？"
        message="仅删除该矢量标注，不会修改原图像素；如果它是尚未烘焙的马赛克，删除后导出也不会再覆盖该区域。"
        onCancel={() => setPendingDelete(null)}
        onConfirm={() => {
          if (!pendingDelete) return;
          const targetLayer = pendingDelete;
          setPendingDelete(null);
          void run(async () => {
            const result = await deleteAnnotation(targetLayer.id);
            setMessage(result.message);
          });
        }}
      />
      <ConfirmDialog
        open={confirmMosaic}
        title="确认烘焙马赛克并导出？"
        message={`当前有 ${visibleMosaicCount} 个可见马赛克图层。继续后将不可逆覆盖其下方像素、移除这些图层并登记保护区域；工作副本也会更新，且没有撤销。`}
        onCancel={() => setConfirmMosaic(false)}
        onConfirm={() => void run(async () => {
          if (needsUnprotectedConfirm && !allowUnprotected) {
            setConfirmMosaic(false);
            setConfirmUnprotected(true);
            return;
          }
          await performExport(true);
        })}
      />
      <ConfirmDialog
        open={confirmExport}
        title="导出前权利确认"
        message="请确认你对图片中可识别内容拥有处理与导出权利。打码与已烘焙马赛克直接覆盖像素且不可撤销；原始文件不会被覆盖。"
        onCancel={() => setConfirmExport(false)}
        onConfirm={() => void run(async () => { await performExport(false); })}
      />
      <ConfirmDialog
        open={confirmUnprotected}
        title="确认导出无保护标记的成品？"
        message="当前选择不会为成品写入内嵌标记或 .pfprotect 侧车。文件移动、重命名或侧车丢失后，重新打开将无法恢复打码保护区域。仅在明确接受该风险时继续。"
        onCancel={() => setConfirmUnprotected(false)}
        onConfirm={() => {
          setAllowUnprotected(true);
          setConfirmUnprotected(false);
          if (visibleMosaicCount > 0) setConfirmMosaic(true);
          else setConfirmExport(true);
        }}
      />
    </section>
  );
}
