import { useI18n } from '../i18n'

interface BrandMarkProps {
  /** Side length of the logo tile in px. */
  size?: number
  /** Show the localized app name beside the mark. */
  showText?: boolean
}

/**
 * Inline SVG logo matching the canonical DropShrink mark pixel-for-pixel:
 * dark squircle (#151A20) with four 45-degree chamfered mint inward chevrons
 * (#3DF9CA) and a rounded square center core.
 */
export function BrandMark({ size = 28, showText = true }: BrandMarkProps) {
  const { t } = useI18n()

  return (
    <div className="flex shrink-0 items-center gap-2.5">
      <svg
        width={size}
        height={size}
        viewBox="0 0 1024 1024"
        role="img"
        aria-hidden="true"
        className="shrink-0 sm:drop-shadow-[0_4px_12px_rgba(61,249,202,0.22)]"
      >
        <rect x="0" y="0" width="1024" height="1024" rx="236" fill="#151A20" />
        <g fill="#3DF9CA">
          <path d="M144.0 226.0 Q144.0 162.0 208.0 162.0 L372.4 162.0 Q396.0 162.0 412.9 178.5 L464.5 228.9 Q482.0 246.0 482.0 270.4 L482.0 356.2 Q482.0 416.0 440.7 372.7 L359.7 288.0 Q352.0 280.0 340.9 280.0 L292.0 280.0 Q266.0 280.0 266.0 306.0 L266.0 344.8 Q266.0 356.0 274.2 363.7 L360.0 444.5 Q404.0 486.0 343.5 486.0 L249.5 486.0 Q228.0 486.0 211.7 472.0 L164.3 431.4 Q144.0 414.0 144.0 387.3 Z" />
          <path d="M880.0 226.0 Q880.0 162.0 816.0 162.0 L651.6 162.0 Q628.0 162.0 611.1 178.5 L559.5 228.9 Q542.0 246.0 542.0 270.4 L542.0 356.2 Q542.0 416.0 583.3 372.7 L664.3 288.0 Q672.0 280.0 683.1 280.0 L732.0 280.0 Q758.0 280.0 758.0 306.0 L758.0 344.8 Q758.0 356.0 749.8 363.7 L664.0 444.5 Q620.0 486.0 680.5 486.0 L774.5 486.0 Q796.0 486.0 812.3 472.0 L859.7 431.4 Q880.0 414.0 880.0 387.3 Z" />
          <path d="M144.0 798.0 Q144.0 862.0 208.0 862.0 L372.4 862.0 Q396.0 862.0 412.9 845.5 L464.5 795.1 Q482.0 778.0 482.0 753.6 L482.0 667.8 Q482.0 608.0 440.7 651.3 L359.7 736.0 Q352.0 744.0 340.9 744.0 L292.0 744.0 Q266.0 744.0 266.0 718.0 L266.0 679.2 Q266.0 668.0 274.2 660.3 L360.0 579.5 Q404.0 538.0 343.5 538.0 L249.5 538.0 Q228.0 538.0 211.7 552.0 L164.3 592.6 Q144.0 610.0 144.0 636.7 Z" />
          <path d="M880.0 798.0 Q880.0 862.0 816.0 862.0 L651.6 862.0 Q628.0 862.0 611.1 845.5 L559.5 795.1 Q542.0 778.0 542.0 753.6 L542.0 667.8 Q542.0 608.0 583.3 651.3 L664.3 736.0 Q672.0 744.0 683.1 744.0 L732.0 744.0 Q758.0 744.0 758.0 718.0 L758.0 679.2 Q758.0 668.0 749.8 660.3 L664.0 579.5 Q620.0 538.0 680.5 538.0 L774.5 538.0 Q796.0 538.0 812.3 552.0 L859.7 592.6 Q880.0 610.0 880.0 636.7 Z" />
          <rect x="446" y="446" width="132" height="132" rx="30" />
        </g>
      </svg>
      {showText && (
        <span className="text-sm font-bold tracking-tight text-zinc-100">
          {t('app.name')}
        </span>
      )}
    </div>
  )
}
