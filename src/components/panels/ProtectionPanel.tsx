import type { ProtectionSource } from '../../types/ipc';
import { protectionSummary } from '../../utils/protection';

interface ProtectionPanelProps {
  tagCount: number;
  source: ProtectionSource;
  warnings: string[];
}

/** 展示跨会话保护来源、区域数量及损坏/缺失警告。 */
export function ProtectionPanel({ tagCount, source, warnings }: ProtectionPanelProps) {
  return (
    <aside className={`panel protection-panel${tagCount > 0 ? ' protected' : ''}`}>
      <h3>打码保护</h3>
      <p className="protection-summary">{protectionSummary(tagCount, source)}</p>
      {tagCount > 0 ? (
        <p className="muted">这些区域在重新打开后仍不可被去水印或覆盖操作处理。</p>
      ) : (
        <p className="muted">未检测到标记不代表图片从未打码；去水印前请人工复核。</p>
      )}
      {warnings.length > 0 && (
        <ul className="protection-warnings">
          {warnings.map((warning, index) => (
            <li key={`${index}-${warning.slice(0, 12)}`}>{warning}</li>
          ))}
        </ul>
      )}
    </aside>
  );
}
