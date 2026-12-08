interface FormatBadgeProps {
  format: string;
  writable: boolean;
}

export function FormatBadge({ format, writable }: FormatBadgeProps) {
  return <span className={`format-badge ${writable ? 'writable' : 'read-only'}`}>{format}</span>;
}
