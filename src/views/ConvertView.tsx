import { useState } from 'react';
import { ImageCanvas } from '../components/canvas/ImageCanvas';
import { FormatBadge } from '../components/common/FormatBadge';
import { ConfirmDialog } from '../components/common/ConfirmDialog';
import { useImageDoc } from '../hooks/useImageDoc';
import { useEditorStore } from '../store/editor';
import { formatIpcError } from '../utils/error';
import { needsUnprotectedConfirmation, type SidecarMode } from '../utils/protection';
import { ProtectionPanel } from '../components/panels/ProtectionPanel';

const FORMATS = [
  { name: 'png', writable: true },
  { name: 'jpeg', writable: true },
  { name: 'webp', writable: true },
  { name: 'bmp', writable: true },
  { name: 'tiff', writable: false },
  { name: 'gif', writable: false },
  { name: 'avif', writable: false },
  { name: 'heic', writable: false },
];

/** 格式转换工作区：复用单图工作副本和同一转换服务。 */
export function ConvertView() {
  const { docId, open, convert, clearMetadata, preview } = useImageDoc();
  const docSize = useEditorStore((state) => state.docSize);
  const revision = useEditorStore((state) => state.opRevision);
  const protectionTags = useEditorStore((state) => state.protectionTags);
  const protectionSource = useEditorStore((state) => state.protectionSource);
  const protectionWarnings = useEditorStore((state) => state.protectionWarnings);
  const layers = useEditorStore((state) => state.layers);
  const selectedLayerId = useEditorStore((state) => state.selectedLayerId);
  const selectLayer = useEditorStore((state) => state.selectLayer);
  const [path, setPath] = useState('');
  const [target, setTarget] = useState('webp');
  const [quality, setQuality] = useState(90);
  const [outputPath, setOutputPath] = useState('');
  const [overwrite, setOverwrite] = useState(false);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [confirmMosaic, setConfirmMosaic] = useState(false);
  const [sidecarMode, setSidecarMode] = useState<SidecarMode>('auto');
  const [allowUnprotected, setAllowUnprotected] = useState(false);
  const visibleMosaicCount = layers.filter((layer) => layer.visible && layer.kind === 'mosaic').length;
  const needsUnprotectedConfirm = needsUnprotectedConfirmation({
    target,
    tagCount: protectionTags.length + visibleMosaicCount,
    sidecarMode,
  });

  const reportError = (error: unknown) => {
    setMessage(formatIpcError(error));
  };

  return (
    <section className="view">
      <header className="view-header">
        <div>
          <h2>格式转换</h2>
          <p className="muted">真实编码、质量控制与元数据清理；不覆盖原始文件</p>
        </div>
      </header>
      <div className="workspace">
        <div className="canvas-column">
          <div className="toolbar">
            <input aria-label="图片路径" value={path} placeholder="输入本地图片路径"
              onChange={(event) => setPath(event.target.value)} />
            <button type="button" disabled={busy || !path.trim()} onClick={() => void (async () => {
              setBusy(true);
              try {
                const doc = await open(path.trim());
                setMessage(`已打开 ${doc.width}×${doc.height} 图片`);
              } catch (error) {
                reportError(error);
              } finally {
                setBusy(false);
              }
            })()}>打开</button>
          </div>
          <ImageCanvas docId={docId} width={docSize.width} height={docSize.height}
            revision={revision} layers={layers} selectedLayerId={selectedLayerId}
            activeTool="select" onSelectLayer={selectLayer} loadPreview={preview} />
          <div className="toolbar">
            <select aria-label="目标格式" value={target} onChange={(event) => setTarget(event.target.value)}>
              {FORMATS.filter((format) => format.writable).map((format) => (
                <option key={format.name} value={format.name}>{format.name.toUpperCase()}</option>
              ))}
            </select>
            {(target === 'jpeg' || target === 'webp') && (
              <label className="inline-field">
                质量 {quality}
                <input type="range" min={1} max={100} value={quality}
                  onChange={(event) => setQuality(Number(event.target.value))} />
              </label>
            )}
            <input aria-label="输出完整路径" value={outputPath}
              placeholder="输出完整路径（可留空，默认进入 exports）"
              onChange={(event) => setOutputPath(event.target.value)} />
            <label className="inline-field">
              侧车
              <select value={sidecarMode} onChange={(event) => {
                setSidecarMode(event.target.value as SidecarMode);
                setAllowUnprotected(false);
              }}>
                <option value="auto">自动</option>
                <option value="always">始终额外写入</option>
                <option value="never">不写侧车</option>
              </select>
            </label>
            <label className="checkbox">
              <input type="checkbox" checked={overwrite} onChange={(event) => setOverwrite(event.target.checked)} />
              允许覆盖非源文件及侧车
            </label>
            {needsUnprotectedConfirm && (
              <label className="checkbox danger-check">
                <input type="checkbox" checked={allowUnprotected}
                  onChange={(event) => setAllowUnprotected(event.target.checked)} />
                明确允许导出无跨会话保护的 BMP 成品
              </label>
            )}
            <button type="button" disabled={busy || !docId} onClick={() => {
              if (visibleMosaicCount > 0) {
                setConfirmMosaic(true);
                return;
              }
              if (needsUnprotectedConfirm && !allowUnprotected) {
                setMessage('请先勾选无标记导出确认，或把侧车策略改为自动/始终');
                return;
              }
              setConfirm(true);
            }}>转换并导出</button>
          </div>
          <p className="status" role="status">{message}</p>
        </div>
        <div className="side-column">
          <ProtectionPanel tagCount={protectionTags.length} source={protectionSource}
            warnings={protectionWarnings} />
          <div className="panel">
            <h3>格式能力</h3>
            <div className="badges">
              {FORMATS.map((format) => (
                <FormatBadge key={format.name} format={format.name} writable={format.writable} />
              ))}
            </div>
            <p className="muted">AVIF/HEIC 等扩展解码器、动图与完整色彩管理将在后续任务接入。</p>
          </div>
        </div>
      </div>
      <ConfirmDialog
        open={confirm}
        title="导出前确认"
        message="转换导出将重新编码图像，不复制源文件 EXIF/GPS；PNG/JPEG/WebP 保留 PixelForge 内嵌保护标记，其他格式按所选策略写入 .pfprotect 侧车。"
        onCancel={() => setConfirm(false)}
        onConfirm={() => void (async () => {
          setBusy(true);
          try {
            await clearMetadata('exif,gps');
            const result = await convert(target, {
              quality,
              overwrite,
              output_path: outputPath.trim() || undefined,
              matte: '#ffffff',
              sidecar: sidecarMode,
              allow_unprotected: allowUnprotected,
              bake_mosaic: true,
            });
            setConfirm(false);
            setMessage(`${result.message}；输出：${result.output_path ?? '未知'}`);
          } catch (error) {
            reportError(error);
          } finally {
            setBusy(false);
          }
        })()}
      />
      <ConfirmDialog
        open={confirmMosaic}
        title="确认烘焙马赛克并转换？"
        message={`当前有 ${visibleMosaicCount} 个可见马赛克图层。继续将不可逆覆盖下方像素、移除图层并登记保护区域；此操作没有撤销。`}
        onCancel={() => setConfirmMosaic(false)}
        onConfirm={() => {
          setConfirmMosaic(false);
          if (needsUnprotectedConfirm && !allowUnprotected) {
            setMessage('请先勾选无标记导出确认，或把侧车策略改为自动/始终，再点击转换');
            return;
          }
          setConfirm(true);
        }}
      />
    </section>
  );
}
