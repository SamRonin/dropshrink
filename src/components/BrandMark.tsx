import { useI18n } from '../i18n'

interface BrandMarkProps {
  /** Side length of the logo tile in px. */
  size?: number
}

/**
 * Inline SVG logo: dark squircle (#151A20) with four inward-pointing mint
 * compression chevrons (#3DF9CA) and a compressed center core, plus the app name.
 */
export function BrandMark({ size = 28 }: BrandMarkProps) {
  const { t } = useI18n()

  return (
    <div className="flex shrink-0 items-center gap-2.5">
      <svg
        width={size}
        height={size}
        viewBox="0 0 1024 1024"
        role="img"
        aria-hidden="true"
        className="shrink-0 drop-shadow-[0_4px_12px_rgba(61,249,202,0.25)]"
      >
        <rect x="0" y="0" width="1024" height="1024" rx="224" fill="#151A20" />
        <g fill="#3DF9CA">
          <path d="M180 218 C180 197 197 180 218 180 H392 C412 180 429 194 433 213 L452 308 C456 327 441 345 421 345 H345 V421 C345 441 327 456 308 452 L213 433 C194 429 180 412 180 392 Z" />
          <path d="M844 218 C844 197 827 180 806 180 H632 C612 180 595 194 591 213 L572 308 C568 327 583 345 603 345 H679 V421 C679 441 697 456 716 452 L811 433 C830 429 844 412 844 392 Z" />
          <path d="M180 806 C180 827 197 844 218 844 H392 C412 844 429 830 433 811 L452 716 C456 697 441 679 421 679 H345 V603 C345 583 327 568 308 572 L213 591 C194 595 180 612 180 632 Z" />
          <path d="M844 806 C844 827 827 844 806 844 H632 C612 844 595 830 591 811 L572 716 C568 697 583 679 603 679 H679 V603 C679 583 697 568 716 572 L811 591 C830 595 844 612 844 632 Z" />
          <rect x="444" y="444" width="136" height="136" rx="34" />
        </g>
      </svg>
      <span className="text-sm font-bold tracking-tight text-zinc-100">
        {t('app.name')}
      </span>
    </div>
  )
}
